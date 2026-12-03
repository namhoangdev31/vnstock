use std::time::{Duration, Instant};

use chrono::Utc;
use clap::{Parser, Subcommand};
use sqlx::PgPool;
use uuid::Uuid;

use crate::{
    auth::hash_password,
    domain::indicators,
};

#[derive(Parser, Debug)]
#[command(name = "vistocks-backend", version, about = "Vistocks standalone Rust backend, worker, cron & CLI")]
pub struct Cli {
    #[command(subcommand)]
    pub command: Option<Commands>,
}

#[derive(Subcommand, Debug)]
pub enum Commands {
    /// Start the Axum HTTP & WebSocket server (default)
    Serve,
    /// Run the 24/7 autonomous MarketWorker FSM with PostgreSQL advisory lock
    Worker {
        /// Run only one cycle and exit
        #[arg(long, default_value_t = false)]
        once: bool,
    },
    /// Seed initial superuser data (replaces app/initial_data.py)
    Seed,
    /// Run scheduled cron jobs (replaces app/cron/*)
    Cron {
        #[command(subcommand)]
        job: CronJob,
    },
    /// Refresh screener_snapshot from latest OHLCV and ratios
    Ingest,
    /// Benchmark screener query latency (replaces backend/scripts/benchmark_screener.py)
    BenchmarkScreener {
        #[arg(long, default_value_t = 10)]
        iterations: usize,
    },
    /// Run SQLx database migrations
    Migrate,
}

#[derive(Subcommand, Debug)]
pub enum CronJob {
    /// Sync active symbol metadata from vnstock via PyO3 and log sync status
    SyncSymbols,
    /// Sync daily OHLCV bars from vnstock via PyO3 and log sync status
    SyncDaily {
        #[arg(long, default_value_t = 30)]
        limit: i64,
    },
    /// Sync quarterly financial reports from vnstock via PyO3
    SyncFinancials {
        #[arg(long, default_value_t = 20)]
        limit: i64,
    },
    /// Purge raw intraday ticks older than retention days (AGENTS §7.2)
    PurgeTicks {
        #[arg(long, default_value_t = 30)]
        retention_days: i64,
    },
}

const WORKER_ADVISORY_LOCK_ID: i64 = 8_823_910_248_102;

fn poll_interval_for_phase(phase: &str) -> Duration {
    match phase {
        "PRE_ATC_SETUP" | "ATC" => Duration::from_millis(500),
        "ATO" | "MORNING_CONTINUOUS" | "AFTERNOON_CONTINUOUS" => Duration::from_secs(1),
        "PRE_OPEN" => Duration::from_secs(30),
        "MIDDAY_BREAK" | "POST_MARKET" => Duration::from_secs(60),
        _ => Duration::from_secs(300),
    }
}

pub async fn run_migrations(db: &PgPool) -> Result<(), Box<dyn std::error::Error>> {
    sqlx::migrate!("./migrations").run(db).await?;
    tracing::info!("SQLx migrations applied successfully");
    Ok(())
}

pub async fn run_seed(db: &PgPool) -> Result<(), Box<dyn std::error::Error>> {
    let email = std::env::var("FIRST_SUPERUSER")
        .unwrap_or_else(|_| "admin@example.com".to_string())
        .trim()
        .to_lowercase();
    let password = std::env::var("FIRST_SUPERUSER_PASSWORD")
        .unwrap_or_else(|_| "changethis".to_string());

    let existing: Option<Uuid> =
        sqlx::query_scalar(r#"SELECT id FROM "user" WHERE lower(email) = $1"#)
            .bind(&email)
            .fetch_optional(db)
            .await?;

    if existing.is_some() {
        tracing::info!("Superuser {email} already exists; skipping seed");
        return Ok(());
    }

    let hashed = tokio::task::spawn_blocking(move || hash_password(&password))
        .await??;
    sqlx::query(
        r#"INSERT INTO "user" (id, email, is_active, is_superuser, full_name, hashed_password, created_at)
           VALUES ($1, $2, true, true, 'Admin', $3, $4)"#,
    )
    .bind(Uuid::new_v4())
    .bind(&email)
    .bind(hashed)
    .bind(Utc::now())
    .execute(db)
    .await?;

    tracing::info!("Seeded superuser {email}");
    Ok(())
}

pub async fn run_worker(db: &PgPool, once: bool) -> Result<(), Box<dyn std::error::Error>> {
    let acquired: bool = sqlx::query_scalar("SELECT pg_try_advisory_lock($1)")
        .bind(WORKER_ADVISORY_LOCK_ID)
        .fetch_one(db)
        .await?;

    if !acquired {
        tracing::warn!("Another MarketWorker holds advisory lock {WORKER_ADVISORY_LOCK_ID}; exiting");
        return Ok(());
    }
    tracing::info!("MarketWorker acquired PostgreSQL advisory lock {WORKER_ADVISORY_LOCK_ID}");

    loop {
        let phase = indicators::vn_session_phase();
        let now = Utc::now();

        let _ = sqlx::query(
            r#"INSERT INTO daemon_session_log (id, session_phase, status, metadata_info, created_at)
               VALUES ($1, $2, 'completed', $3, $4)"#,
        )
        .bind(Uuid::new_v4())
        .bind(phase)
        .bind(serde_json::json!({ "worker": "rust-tokio" }))
        .bind(now)
        .execute(db)
        .await;

        if once {
            break;
        }

        let sleep_dur = poll_interval_for_phase(phase);
        tokio::select! {
            _ = tokio::signal::ctrl_c() => {
                tracing::info!("MarketWorker received shutdown signal");
                break;
            }
            _ = tokio::time::sleep(sleep_dur) => {}
        }
    }

    let _ = sqlx::query("SELECT pg_advisory_unlock($1)")
        .bind(WORKER_ADVISORY_LOCK_ID)
        .execute(db)
        .await;
    Ok(())
}

pub async fn run_cron(db: &PgPool, job: CronJob) -> Result<(), Box<dyn std::error::Error>> {
    let started = Utc::now();
    let http = reqwest::Client::builder().build()?;
    match job {
        CronJob::SyncSymbols => {
            match crate::market_client::fetch_vnstock_symbols(&http, None).await {
                Ok(val) => {
                    let mut syms: Vec<String> = Vec::new();
                    let mut names: Vec<Option<String>> = Vec::new();
                    let mut exchanges: Vec<String> = Vec::new();
                    if let Some(arr) = val.as_array() {
                        for item in arr {
                            let Some(sym) = item
                                .get("symbol")
                                .or_else(|| item.get("ticker"))
                                .and_then(|v| v.as_str())
                                .map(|s| s.trim().to_uppercase())
                                .filter(|s| !s.is_empty())
                            else {
                                continue;
                            };
                            if syms.contains(&sym) {
                                continue;
                            }
                            let organ_name = item
                                .get("organ_name")
                                .or_else(|| item.get("organName"))
                                .and_then(|v| v.as_str())
                                .map(str::to_string);
                            let exchange = item
                                .get("exchange")
                                .and_then(|v| v.as_str())
                                .map(|s| s.trim().to_uppercase())
                                .filter(|s| !s.is_empty())
                                .unwrap_or_else(|| "HOSE".to_string());
                            syms.push(sym);
                            names.push(organ_name);
                            exchanges.push(exchange);
                        }
                    }

                    let synced = if syms.is_empty() {
                        0i32
                    } else {
                        let res = sqlx::query(
                            r#"INSERT INTO stock_symbol (id, symbol, organ_name, exchange, asset_type, is_active, updated_at)
                               SELECT gen_random_uuid(), s, n, e, 'stock', true, NOW()
                               FROM UNNEST($1::text[], $2::text[], $3::text[]) AS t(s, n, e)
                               ON CONFLICT (symbol) DO UPDATE SET
                                   organ_name = COALESCE(EXCLUDED.organ_name, stock_symbol.organ_name),
                                   exchange = EXCLUDED.exchange,
                                   is_active = true,
                                   updated_at = NOW()"#,
                        )
                        .bind(&syms)
                        .bind(&names)
                        .bind(&exchanges)
                        .execute(db)
                        .await;
                        match res {
                            Ok(r) => r.rows_affected() as i32,
                            Err(e) => {
                                tracing::warn!("cron sync-symbols batch upsert failed: {e}");
                                0
                            }
                        }
                    };
                    let _ = sqlx::query(
                        r#"INSERT INTO data_sync_log (id, sync_type, status, records_processed, started_at, finished_at)
                           VALUES ($1, 'cron_sync_symbols', 'SUCCESS', $2, $3, $4)"#,
                    )
                    .bind(Uuid::new_v4())
                    .bind(synced as i64)
                    .bind(started)
                    .bind(Utc::now())
                    .execute(db)
                    .await;
                    tracing::info!("cron sync-symbols upserted {synced} symbols via Pure Rust VCI client");
                }
                Err(err) => {
                    tracing::warn!("cron sync-symbols VCI fetch failed: {err}");
                    let _ = sqlx::query(
                        r#"INSERT INTO data_sync_log (id, sync_type, status, records_processed, error_message, started_at, finished_at)
                           VALUES ($1, 'cron_sync_symbols', 'FAILED', 0, $2, $3, $4)"#,
                    )
                    .bind(Uuid::new_v4())
                    .bind(&err)
                    .bind(started)
                    .bind(Utc::now())
                    .execute(db)
                    .await;
                }
            }
        }
        CronJob::SyncDaily { limit } => {
            let symbols: Vec<String> = sqlx::query_scalar(
                r#"SELECT symbol FROM stock_symbol
                   WHERE is_active = true AND UPPER(asset_type) IN ('STOCK', 'EQUITY') AND length(symbol) = 3
                   ORDER BY symbol ASC
                   LIMIT $1"#,
            )
            .bind(limit.clamp(1, 500))
            .fetch_all(db)
            .await
            .unwrap_or_default();

            let today = Utc::now().with_timezone(&chrono_tz::Asia::Ho_Chi_Minh).date_naive();
            let start_str = (today - chrono::Duration::days(14)).format("%Y-%m-%d").to_string();
            let end_str = today.format("%Y-%m-%d").to_string();
            let mut synced = 0i32;

            for sym in &symbols {
                match crate::market_client::fetch_vnstock_quote_history(
                    &http,
                    sym.clone(),
                    start_str.clone(),
                    end_str.clone(),
                    "1D".to_string(),
                )
                .await
                {
                    Ok(val) => {
                        if let Some(arr) = val.as_array() {
                            for bar in arr {
                                let date_raw = bar
                                    .get("time")
                                    .or_else(|| bar.get("tradingDate"))
                                    .and_then(|v| v.as_str())
                                    .unwrap_or("");
                                let Ok(trading_date) = chrono::NaiveDate::parse_from_str(
                                    date_raw.get(..10).unwrap_or(date_raw),
                                    "%Y-%m-%d",
                                ) else {
                                    continue;
                                };
                                let open = bar.get("open").and_then(|v| v.as_f64()).unwrap_or(0.0);
                                let high = bar.get("high").and_then(|v| v.as_f64()).unwrap_or(0.0);
                                let low = bar.get("low").and_then(|v| v.as_f64()).unwrap_or(0.0);
                                let close = bar.get("close").and_then(|v| v.as_f64()).unwrap_or(0.0);
                                let volume = bar.get("volume").and_then(|v| v.as_i64()).unwrap_or(0);
                                if close <= 0.0 {
                                    continue;
                                }
                                match sqlx::query(
                                    r#"INSERT INTO stock_ohlcv_daily (id, symbol, trading_date, open, high, low, close, volume, source)
                                       VALUES ($1, $2, $3, $4, $5, $6, $7, $8, 'VCI')
                                       ON CONFLICT (symbol, trading_date) DO UPDATE SET
                                           open = EXCLUDED.open,
                                           high = EXCLUDED.high,
                                           low = EXCLUDED.low,
                                           close = EXCLUDED.close,
                                           volume = EXCLUDED.volume"#,
                                )
                                .bind(Uuid::new_v4())
                                .bind(sym)
                                .bind(trading_date)
                                .bind(open)
                                .bind(high)
                                .bind(low)
                                .bind(close)
                                .bind(volume)
                                .execute(db)
                                .await
                                {
                                    Ok(_) => synced += 1,
                                    Err(e) => tracing::warn!("sync-daily insert failed for {sym}: {e}"),
                                }
                            }
                        }
                    }
                    Err(e) => tracing::warn!("sync-daily VCI fetch failed for {sym}: {e}"),
                }
                tokio::time::sleep(Duration::from_millis(300)).await;
            }

            let _ = sqlx::query(
                r#"INSERT INTO data_sync_log (id, sync_type, status, records_processed, started_at, finished_at)
                   VALUES ($1, 'cron_sync_daily', 'SUCCESS', $2, $3, $4)"#,
            )
            .bind(Uuid::new_v4())
            .bind(synced as i64)
            .bind(started)
            .bind(Utc::now())
            .execute(db)
            .await;
            tracing::info!("cron sync-daily upserted {synced} bars across {} symbols via Pure Rust VCI client", symbols.len());
        }
        CronJob::SyncFinancials { limit } => {
            let symbols: Vec<String> = sqlx::query_scalar(
                r#"SELECT symbol FROM stock_symbol
                   WHERE is_active = true AND UPPER(asset_type) IN ('STOCK', 'EQUITY') AND length(symbol) = 3
                   ORDER BY symbol ASC
                   LIMIT $1"#,
            )
            .bind(limit.clamp(1, 200))
            .fetch_all(db)
            .await
            .unwrap_or_default();

            let mut synced = 0i32;
            for sym in &symbols {
                match crate::market_client::fetch_vnstock_financials(
                    &http,
                    sym.clone(),
                    "income_statement".to_string(),
                    "quarter".to_string(),
                )
                .await
                {
                    Ok(val) => {
                        if let Some(arr) = val.as_array() {
                            for row in arr.iter().take(4) {
                                let year = row
                                    .get("yearReport")
                                    .or_else(|| row.get("year"))
                                    .and_then(|v| v.as_i64())
                                    .unwrap_or(0) as i32;
                                let quarter = row
                                    .get("lengthReport")
                                    .or_else(|| row.get("quarter"))
                                    .and_then(|v| v.as_i64())
                                    .unwrap_or(0) as i32;
                                if year <= 0 {
                                    continue;
                                }
                                match sqlx::query(
                                    r#"INSERT INTO financial_report (id, symbol, report_type, report_scope, period, year, quarter, is_audited, source, data, updated_at)
                                       VALUES ($1, $2, 'income_statement', 'CONSOLIDATED', 'quarter', $3, $4, false, 'VCI', $5, NOW())"#,
                                )
                                .bind(Uuid::new_v4())
                                .bind(sym)
                                .bind(year)
                                .bind(quarter)
                                .bind(row)
                                .execute(db)
                                .await
                                {
                                    Ok(_) => synced += 1,
                                    Err(e) => tracing::warn!("sync-financials insert failed for {sym}: {e}"),
                                }
                            }
                        }
                    }
                    Err(e) => tracing::warn!("sync-financials VCI fetch failed for {sym}: {e}"),
                }
                tokio::time::sleep(Duration::from_millis(300)).await;
            }

            let _ = sqlx::query(
                r#"INSERT INTO data_sync_log (id, sync_type, status, records_processed, started_at, finished_at)
                   VALUES ($1, 'cron_sync_financials', 'SUCCESS', $2, $3, $4)"#,
            )
            .bind(Uuid::new_v4())
            .bind(synced as i64)
            .bind(started)
            .bind(Utc::now())
            .execute(db)
            .await;
            tracing::info!("cron sync-financials synced {synced} quarterly rows across {} symbols via Pure Rust VCI client", symbols.len());
        }
        CronJob::PurgeTicks { retention_days } => {
            let res = sqlx::query(
                "DELETE FROM stock_tick_intraday WHERE matched_at < NOW() - ($1 || ' days')::interval",
            )
            .bind(retention_days)
            .execute(db)
            .await?;
            let deleted = res.rows_affected() as i32;
            let _ = sqlx::query(
                r#"INSERT INTO data_sync_log (id, sync_type, status, records_processed, started_at, finished_at)
                   VALUES ($1, 'cron_purge_ticks', 'SUCCESS', $2, $3, $4)"#,
            )
            .bind(Uuid::new_v4())
            .bind(deleted as i64)
            .bind(started)
            .bind(Utc::now())
            .execute(db)
            .await;
            tracing::info!("cron purge-ticks deleted {deleted} ticks older than {retention_days} days");
        }
    }
    Ok(())
}

pub async fn run_ingest(db: &PgPool) -> Result<(), Box<dyn std::error::Error>> {
    let res = sqlx::query(
        r#"INSERT INTO screener_snapshot (id, symbol, exchange, icb_name2, close_price, volume, updated_at)
           SELECT DISTINCT ON (s.symbol)
                  s.id, s.symbol, s.exchange, s.icb_name2, d.close, d.volume, NOW()
           FROM stock_symbol s
           LEFT JOIN stock_ohlcv_daily d ON d.symbol = s.symbol
           WHERE s.is_active = true
           ORDER BY s.symbol, d.trading_date DESC NULLS LAST
           ON CONFLICT (symbol) DO UPDATE SET
               close_price = EXCLUDED.close_price,
               volume = EXCLUDED.volume,
               updated_at = NOW()"#,
    )
    .execute(db)
    .await?;
    tracing::info!("Ingest refreshed {} screener_snapshot rows", res.rows_affected());
    Ok(())
}

pub async fn run_benchmark_screener(db: &PgPool, iterations: usize) -> Result<(), Box<dyn std::error::Error>> {
    let mut total_ms = 0.0_f64;
    for i in 0..iterations {
        let t0 = Instant::now();
        let rows: Vec<String> = sqlx::query_scalar(
            "SELECT symbol FROM screener_snapshot ORDER BY market_cap DESC NULLS LAST LIMIT 50",
        )
        .fetch_all(db)
        .await
        .unwrap_or_default();
        let ms = t0.elapsed().as_secs_f64() * 1000.0;
        total_ms += ms;
        tracing::info!("Iteration {}: {} rows in {:.2} ms", i + 1, rows.len(), ms);
    }
    if iterations > 0 {
        tracing::info!("Average screener latency: {:.2} ms", total_ms / (iterations as f64));
    }
    Ok(())
}
