use axum::{
    extract::{Path, Query, State},
    http::StatusCode,
    response::IntoResponse,
    Json,
};
use chrono::NaiveDate;
use serde::Deserialize;

use crate::{auth::CurrentUser, domain::indicators::py_round, AppState};

#[derive(Debug, Deserialize)]
pub struct CandlesQuery {
    pub timeframe: Option<String>,
    pub limit: Option<i64>,
}

#[derive(Debug, Deserialize)]
pub struct BoardQuery {
    pub category: Option<String>,
    pub group: Option<String>,
    pub sector: Option<String>,
    pub search: Option<String>,
    pub limit: Option<i64>,
}

#[derive(Debug, sqlx::FromRow)]
struct DailyCandleRow {
    trading_date: NaiveDate,
    open: f64,
    high: f64,
    low: f64,
    close: f64,
    volume: i64,
}

#[derive(Debug, sqlx::FromRow)]
struct SymbolRow {
    symbol: String,
    organ_name: Option<String>,
    exchange: String,
    icb_name2: Option<String>,
}

pub async fn get_iboard_candles(
    State(state): State<AppState>,
    Path(symbol): Path<String>,
    Query(q): Query<CandlesQuery>,
) -> impl IntoResponse {
    let sym = symbol.trim().to_uppercase();
    let tf = q.timeframe.unwrap_or_else(|| "1D".to_string());
    let limit = q.limit.unwrap_or(60).clamp(5, 300);

    if tf == "1D" || tf == "1W" {
        let rows = sqlx::query_as::<_, DailyCandleRow>(
            r#"SELECT trading_date, open, high, low, close, volume
               FROM stock_ohlcv_daily
               WHERE symbol = $1
               ORDER BY trading_date DESC
               LIMIT $2"#,
        )
        .bind(&sym)
        .bind(limit)
        .fetch_all(&state.db)
        .await;

        match rows {
            Ok(mut list) => {
                list.reverse();
                let out: Vec<serde_json::Value> = list
                    .into_iter()
                    .map(|r| {
                        serde_json::json!({
                            "time": r.trading_date.format("%Y-%m-%d").to_string(),
                            "open": r.open,
                            "high": r.high,
                            "low": r.low,
                            "close": r.close,
                            "volume": r.volume,
                        })
                    })
                    .collect();
                (StatusCode::OK, Json(out)).into_response()
            }
            Err(e) => (
                StatusCode::INTERNAL_SERVER_ERROR,
                Json(serde_json::json!({ "detail": format!("Database error: {e}") })),
            )
                .into_response(),
        }
    } else {
        #[derive(sqlx::FromRow)]
        struct IntradayRow {
            timestamp: chrono::DateTime<chrono::Utc>,
            open: f64,
            high: f64,
            low: f64,
            close: f64,
            volume: i64,
        }
        let rows = sqlx::query_as::<_, IntradayRow>(
            r#"SELECT timestamp, open, high, low, close, volume
               FROM stock_ohlcv_intraday
               WHERE symbol = $1 AND interval = $2
               ORDER BY timestamp DESC
               LIMIT $3"#,
        )
        .bind(&sym)
        .bind(&tf)
        .bind(limit)
        .fetch_all(&state.db)
        .await;

        match rows {
            Ok(mut list) => {
                list.reverse();
                let out: Vec<serde_json::Value> = list
                    .into_iter()
                    .map(|r| {
                        serde_json::json!({
                            "time": r.timestamp.to_rfc3339(),
                            "open": r.open,
                            "high": r.high,
                            "low": r.low,
                            "close": r.close,
                            "volume": r.volume,
                        })
                    })
                    .collect();
                (StatusCode::OK, Json(out)).into_response()
            }
            Err(e) => (
                StatusCode::INTERNAL_SERVER_ERROR,
                Json(serde_json::json!({ "detail": format!("Database error: {e}") })),
            )
                .into_response(),
        }
    }
}

pub async fn get_iboard_indices(State(state): State<AppState>) -> impl IntoResponse {
    let targets = [
        ("VNINDEX", "VN-Index", "HOSE"),
        ("VN30", "VN30", "HOSE"),
        ("HNXINDEX", "HNX-Index", "HNX"),
        ("HNX30", "HNX30", "HNX"),
        ("VN30F1M", "VN30F1M", "DERIVATIVES"),
    ];
    let mut items = Vec::with_capacity(targets.len());
    for (code, name, _ex) in targets {
        let bars = sqlx::query_as::<_, DailyCandleRow>(
            r#"SELECT trading_date, open, high, low, close, volume
               FROM stock_ohlcv_daily WHERE symbol = $1
               ORDER BY trading_date DESC LIMIT 2"#,
        )
        .bind(code)
        .fetch_all(&state.db)
        .await
        .unwrap_or_default();

        if let Some(latest) = bars.first() {
            let prev_close = bars.get(1).map(|b| b.close).unwrap_or(latest.open);
            let chg = py_round(latest.close - prev_close, 2);
            let pct = if prev_close != 0.0 {
                py_round((chg / prev_close) * 100.0, 2)
            } else {
                0.0
            };
            let status = if chg > 0.0 {
                "up"
            } else if chg < 0.0 {
                "down"
            } else {
                "ref"
            };
            items.push(serde_json::json!({
                "index_code": code,
                "name": name,
                "value": latest.close,
                "change": chg,
                "change_percent": pct,
                "volume": latest.volume,
                "status": status,
            }));
        }
    }
    (StatusCode::OK, Json(items)).into_response()
}

pub async fn get_iboard_board(
    State(state): State<AppState>,
    Query(q): Query<BoardQuery>,
) -> impl IntoResponse {
    let limit = q.limit.unwrap_or(50).clamp(1, 200);
    let category = q.category.unwrap_or_else(|| "listed".to_string());
    let group_filter = q.group.as_deref().map(|g| g.trim().to_uppercase());
    let exchange_filter = match group_filter.as_deref() {
        Some("HSX") | Some("HOSE") => Some("HOSE".to_string()),
        Some("HNX") => Some("HNX".to_string()),
        Some("UPCOM") => Some("UPCOM".to_string()),
        _ => None,
    };
    let search_pattern = q.search.as_ref().map(|s| format!("%{}%", s.trim().to_uppercase()));

    let symbols = sqlx::query_as::<_, SymbolRow>(
        r#"SELECT symbol, organ_name, exchange::text, icb_name2
           FROM stock_symbol
           WHERE is_active = true
             AND ($1::text IS NULL OR UPPER(symbol) LIKE $1 OR UPPER(COALESCE(organ_name, '')) LIKE $1)
             AND ($2::text IS NULL OR icb_name2 = $2)
             AND ($3::text IS NULL OR exchange::text = $3)
           ORDER BY symbol ASC
           LIMIT $4"#,
    )
    .bind(&search_pattern)
    .bind(&q.sector)
    .bind(&exchange_filter)
    .bind(limit)
    .fetch_all(&state.db)
    .await
    .unwrap_or_default();

    let mut rows = Vec::with_capacity(symbols.len());
    for sym in symbols {
        let bars = sqlx::query_as::<_, DailyCandleRow>(
            r#"SELECT trading_date, open, high, low, close, volume
               FROM stock_ohlcv_daily WHERE symbol = $1
               ORDER BY trading_date DESC LIMIT 2"#,
        )
        .bind(&sym.symbol)
        .fetch_all(&state.db)
        .await
        .unwrap_or_default();

        if let Some(latest) = bars.first() {
            let ref_p = bars.get(1).map(|b| b.close).unwrap_or(latest.open);
            let chg = py_round(latest.close - ref_p, 2);
            let pct = if ref_p != 0.0 {
                py_round((chg / ref_p) * 100.0, 2)
            } else {
                0.0
            };
            let ratio = match sym.exchange.as_str() {
                "HOSE" => 0.07,
                "HNX" => 0.10,
                _ => 0.15,
            };
            let ceil_p = py_round(ref_p * (1.0 + ratio), 2);
            let flr_p = py_round(ref_p * (1.0 - ratio), 2);
            let status = if latest.close >= ceil_p && ceil_p > 0.0 {
                "ceiling"
            } else if latest.close <= flr_p && flr_p > 0.0 {
                "floor"
            } else if chg > 0.0 {
                "up"
            } else if chg < 0.0 {
                "down"
            } else {
                "ref"
            };
            let val_bil = py_round((latest.close * (latest.volume as f64) * 1000.0) / 1e9, 2);
            rows.push(serde_json::json!({
                "symbol": sym.symbol,
                "name": sym.organ_name.unwrap_or_else(|| sym.symbol.clone()),
                "exchange": sym.exchange,
                "last_price": latest.close,
                "ref_price": ref_p,
                "ceiling_price": ceil_p,
                "floor_price": flr_p,
                "high_price": latest.high,
                "low_price": latest.low,
                "avg_price": py_round((latest.high + latest.low) / 2.0, 2),
                "change": chg,
                "change_percent": pct,
                "volume": latest.volume,
                "value_billion": val_bil,
                "buy_ratio": 0,
                "sell_ratio": 0,
                "foreign_buy": 0,
                "foreign_sell": 0,
                "foreign_room": 0,
                "status": status,
                "sparkline": [latest.close],
                "bid_book": [],
                "ask_book": [],
                "category": category,
                "sector": sym.icb_name2,
                "expiry_date": serde_json::Value::Null,
            }));
        }
    }
    (StatusCode::OK, Json(rows)).into_response()
}

#[derive(Debug, Deserialize)]
pub struct StockDetailQuery {
    pub timeframe: Option<String>,
}

#[derive(Debug, Deserialize)]
pub struct NewsQuery {
    pub limit: Option<i64>,
}

#[derive(Debug, Deserialize)]
pub struct PutThroughQuery {
    pub exchange: Option<String>,
}

pub async fn get_iboard_stock_detail(
    State(state): State<AppState>,
    CurrentUser(_user): CurrentUser,
    Path(symbol): Path<String>,
    Query(q): Query<StockDetailQuery>,
) -> impl IntoResponse {
    let sym = symbol.trim().to_uppercase();
    let timeframe = q.timeframe.unwrap_or_else(|| "1D".to_string());

    let sym_info = sqlx::query(
        r#"SELECT symbol, organ_name, exchange, icb_name2
           FROM stock_symbol WHERE symbol = $1 LIMIT 1"#,
    )
    .bind(&sym)
    .fetch_optional(&state.db)
    .await
    .ok()
    .flatten();

    let bars = sqlx::query_as::<_, DailyCandleRow>(
        r#"SELECT trading_date, open::float8 AS open, high::float8 AS high,
                  low::float8 AS low, close::float8 AS close, COALESCE(volume, 0) AS volume
           FROM stock_ohlcv_daily
           WHERE symbol = $1
           ORDER BY trading_date DESC
           LIMIT 60"#,
    )
    .bind(&sym)
    .fetch_all(&state.db)
    .await
    .unwrap_or_default();

    let ticks = sqlx::query(
        r#"SELECT matched_at, price::float8 AS price, volume, match_type
           FROM stock_tick_intraday
           WHERE symbol = $1
           ORDER BY matched_at DESC
           LIMIT 50"#,
    )
    .bind(&sym)
    .fetch_all(&state.db)
    .await
    .unwrap_or_default();

    let latest_close = bars.first().map(|b| b.close);
    let prev_close = bars.get(1).map(|b| b.close).or(latest_close);
    let (chg, pct) = match (latest_close, prev_close) {
        (Some(c), Some(r)) if r > 0.0 => (Some(py_round(c - r, 2)), Some(py_round((c - r) / r * 100.0, 2))),
        _ => (None, None),
    };

    let mut ordered_bars = bars;
    ordered_bars.reverse();
    let candles: Vec<serde_json::Value> = ordered_bars
        .into_iter()
        .map(|b| {
            serde_json::json!({
                "time": b.trading_date.to_string(),
                "open": b.open,
                "high": b.high,
                "low": b.low,
                "close": b.close,
                "volume": b.volume,
            })
        })
        .collect();

    let time_and_sales: Vec<serde_json::Value> = ticks
        .into_iter()
        .map(|r| {
            serde_json::json!({
                "time": sqlx::Row::get::<chrono::DateTime<chrono::Utc>, _>(&r, "matched_at"),
                "price": sqlx::Row::get::<f64, _>(&r, "price"),
                "volume": sqlx::Row::get::<i64, _>(&r, "volume"),
                "side": sqlx::Row::get::<Option<String>, _>(&r, "match_type"),
            })
        })
        .collect();

    (
        StatusCode::OK,
        Json(serde_json::json!({
            "symbol": sym,
            "name": sym_info.as_ref().and_then(|r| sqlx::Row::get::<Option<String>, _>(r, "organ_name")).unwrap_or_else(|| sym.clone()),
            "exchange": sym_info.as_ref().map(|r| sqlx::Row::get::<String, _>(r, "exchange")).unwrap_or_else(|| "HOSE".to_string()),
            "sector": sym_info.as_ref().and_then(|r| sqlx::Row::get::<Option<String>, _>(r, "icb_name2")),
            "timeframe": timeframe,
            "last_price": latest_close,
            "ref_price": prev_close,
            "change": chg,
            "change_percent": pct,
            "candles": candles,
            "time_and_sales": time_and_sales,
            "bid_book": [],
            "ask_book": [],
        })),
    )
        .into_response()
}

pub async fn get_iboard_market_pulse(
    State(state): State<AppState>,
    CurrentUser(_user): CurrentUser,
) -> impl IntoResponse {
    let breadth = sqlx::query(
        r#"SELECT trading_date, exchange, advancing, declining, unchanged, ad_ratio::float8 AS ad_ratio
           FROM market_breadth
           WHERE exchange = 'HOSE'
           ORDER BY trading_date DESC
           LIMIT 1"#,
    )
    .fetch_optional(&state.db)
    .await
    .ok()
    .flatten();

    let movers_rows = sqlx::query(
        r#"WITH ranked AS (
               SELECT symbol, close::float8 AS close, COALESCE(volume, 0) AS volume,
                      ROW_NUMBER() OVER (PARTITION BY symbol ORDER BY trading_date DESC) AS rn
               FROM stock_ohlcv_daily
           )
           SELECT a.symbol, a.close, b.close AS prev_close, a.volume,
                  CASE WHEN b.close > 0 THEN ((a.close - b.close) / b.close) * 100.0 ELSE 0.0 END AS pct
           FROM ranked a
           JOIN ranked b ON a.symbol = b.symbol AND a.rn = 1 AND b.rn = 2
           ORDER BY ABS(CASE WHEN b.close > 0 THEN ((a.close - b.close) / b.close) * 100.0 ELSE 0.0 END) DESC
           LIMIT 20"#,
    )
    .fetch_all(&state.db)
    .await
    .unwrap_or_default();

    let mut gainers = Vec::new();
    let mut losers = Vec::new();
    for r in movers_rows {
        let pct: f64 = sqlx::Row::get(&r, "pct");
        let item = serde_json::json!({
            "symbol": sqlx::Row::get::<String, _>(&r, "symbol"),
            "last_price": sqlx::Row::get::<f64, _>(&r, "close"),
            "change_percent": py_round(pct, 2),
            "volume": sqlx::Row::get::<i64, _>(&r, "volume"),
        });
        if pct >= 0.0 {
            gainers.push(item);
        } else {
            losers.push(item);
        }
    }

    (
        StatusCode::OK,
        Json(serde_json::json!({
            "as_of": chrono::Utc::now(),
            "breadth": breadth.map(|r| serde_json::json!({
                "trading_date": sqlx::Row::get::<NaiveDate, _>(&r, "trading_date"),
                "exchange": sqlx::Row::get::<String, _>(&r, "exchange"),
                "advancing": sqlx::Row::get::<i32, _>(&r, "advancing"),
                "declining": sqlx::Row::get::<i32, _>(&r, "declining"),
                "unchanged": sqlx::Row::get::<i32, _>(&r, "unchanged"),
                "ad_ratio": sqlx::Row::get::<Option<f64>, _>(&r, "ad_ratio"),
            })),
            "top_gainers": gainers,
            "top_losers": losers,
        })),
    )
        .into_response()
}

pub async fn get_iboard_news(
    State(state): State<AppState>,
    CurrentUser(_user): CurrentUser,
    Query(q): Query<NewsQuery>,
) -> impl IntoResponse {
    let limit = q.limit.unwrap_or(30).clamp(5, 100);
    let rows = sqlx::query(
        r#"SELECT id, symbol, signal_type, action_price::float8 AS action_price, created_at
           FROM signal_log
           ORDER BY created_at DESC
           LIMIT $1"#,
    )
    .bind(limit)
    .fetch_all(&state.db)
    .await
    .unwrap_or_default();

    let items: Vec<serde_json::Value> = rows
        .into_iter()
        .map(|r| {
            let sym: String = sqlx::Row::get(&r, "symbol");
            let sig: String = sqlx::Row::get(&r, "signal_type");
            serde_json::json!({
                "id": sqlx::Row::get::<uuid::Uuid, _>(&r, "id").to_string(),
                "symbol": sym,
                "title": format!("{sym}: Quant signal {sig}"),
                "source": "vistocks-quant",
                "published_at": sqlx::Row::get::<chrono::DateTime<chrono::Utc>, _>(&r, "created_at"),
            })
        })
        .collect();

    (StatusCode::OK, Json(items)).into_response()
}

pub async fn get_iboard_market_breadth(
    State(state): State<AppState>,
    CurrentUser(_user): CurrentUser,
    Path(index_code): Path<String>,
) -> impl IntoResponse {
    let exchange = match index_code.trim().to_uppercase().as_str() {
        "HNXINDEX" | "HNX30" | "HNX" => "HNX",
        "UPCOM" | "UPCOMINDEX" => "UPCOM",
        _ => "HOSE",
    };
    let rows = sqlx::query(
        r#"SELECT trading_date, advancing, declining, unchanged, ad_ratio::float8 AS ad_ratio
           FROM market_breadth
           WHERE exchange = $1
           ORDER BY trading_date DESC
           LIMIT 30"#,
    )
    .bind(exchange)
    .fetch_all(&state.db)
    .await
    .unwrap_or_default();

    let series: Vec<serde_json::Value> = rows
        .into_iter()
        .rev()
        .map(|r| {
            serde_json::json!({
                "trading_date": sqlx::Row::get::<NaiveDate, _>(&r, "trading_date"),
                "advancing": sqlx::Row::get::<i32, _>(&r, "advancing"),
                "declining": sqlx::Row::get::<i32, _>(&r, "declining"),
                "unchanged": sqlx::Row::get::<i32, _>(&r, "unchanged"),
                "ad_ratio": sqlx::Row::get::<Option<f64>, _>(&r, "ad_ratio"),
            })
        })
        .collect();

    (
        StatusCode::OK,
        Json(serde_json::json!({
            "index_code": index_code.trim().to_uppercase(),
            "exchange": exchange,
            "series": series,
        })),
    )
        .into_response()
}

pub async fn get_iboard_market_breadth_detail(
    State(state): State<AppState>,
    CurrentUser(_user): CurrentUser,
    Path(index_code): Path<String>,
) -> impl IntoResponse {
    let exchange = match index_code.trim().to_uppercase().as_str() {
        "HNXINDEX" | "HNX30" | "HNX" => "HNX",
        "UPCOM" | "UPCOMINDEX" => "UPCOM",
        _ => "HOSE",
    };
    let rows = sqlx::query(
        r#"WITH ranked AS (
               SELECT d.symbol, d.close::float8 AS close,
                      ROW_NUMBER() OVER (PARTITION BY d.symbol ORDER BY d.trading_date DESC) AS rn
               FROM stock_ohlcv_daily d
               JOIN stock_symbol s ON s.symbol = d.symbol
               WHERE s.exchange = $1 AND s.is_active = true
           )
           SELECT a.symbol, a.close,
                  CASE WHEN b.close > 0 THEN ((a.close - b.close) / b.close) * 100.0 ELSE 0.0 END AS pct
           FROM ranked a
           JOIN ranked b ON a.symbol = b.symbol AND a.rn = 1 AND b.rn = 2
           LIMIT 200"#,
    )
    .bind(exchange)
    .fetch_all(&state.db)
    .await
    .unwrap_or_default();

    let mut ceiling = Vec::new();
    let mut up = Vec::new();
    let mut unchanged = Vec::new();
    let mut down = Vec::new();
    let mut floor = Vec::new();

    for r in rows {
        let sym: String = sqlx::Row::get(&r, "symbol");
        let pct: f64 = sqlx::Row::get(&r, "pct");
        let item = serde_json::json!({ "symbol": sym, "change_percent": py_round(pct, 2) });
        if pct >= 6.8 {
            ceiling.push(item);
        } else if pct > 0.05 {
            up.push(item);
        } else if pct < -6.8 {
            floor.push(item);
        } else if pct < -0.05 {
            down.push(item);
        } else {
            unchanged.push(item);
        }
    }

    (
        StatusCode::OK,
        Json(serde_json::json!({
            "index_code": index_code.trim().to_uppercase(),
            "buckets": {
                "ceiling": ceiling,
                "up": up,
                "unchanged": unchanged,
                "down": down,
                "floor": floor,
            },
        })),
    )
        .into_response()
}

pub async fn get_iboard_put_through(
    CurrentUser(_user): CurrentUser,
    Query(q): Query<PutThroughQuery>,
) -> impl IntoResponse {
    let exchange = q.exchange.unwrap_or_else(|| "HSX".to_string()).to_uppercase();
    (
        StatusCode::OK,
        Json(serde_json::json!({
            "exchange": exchange,
            "total_volume": 0,
            "total_value": 0.0,
            "trades": [],
        })),
    )
        .into_response()
}

pub async fn iboard_ws_handler(
    ws: axum::extract::ws::WebSocketUpgrade,
    State(state): State<AppState>,
) -> impl IntoResponse {
    ws.on_upgrade(move |socket| handle_iboard_ws(socket, state))
}

async fn handle_iboard_ws(mut socket: axum::extract::ws::WebSocket, state: AppState) {
    use axum::extract::ws::Message;
    let _ = socket
        .send(Message::Text(
            serde_json::json!({
                "type": "connected",
                "channels": ["indices", "board"],
                "runtime": "rust-axum-ws"
            })
            .to_string()
            .into(),
        ))
        .await;

    while let Some(Ok(msg)) = socket.recv().await {
        match msg {
            Message::Text(text) => {
                if let Ok(val) = serde_json::from_str::<serde_json::Value>(&text) {
                    let action = val.get("action").and_then(|v| v.as_str()).unwrap_or("");
                    if action == "ping" {
                        let _ = socket
                            .send(Message::Text(
                                serde_json::json!({ "type": "pong", "ts": chrono::Utc::now().timestamp() })
                                    .to_string()
                                    .into(),
                            ))
                            .await;
                    } else if action == "subscribe" {
                        let channel = val.get("channel").and_then(|v| v.as_str()).unwrap_or("indices");
                        let count: i64 = sqlx::query_scalar("SELECT COUNT(*) FROM stock_symbol WHERE is_active = true")
                            .fetch_one(&state.db)
                            .await
                            .unwrap_or(0);
                        let _ = socket
                            .send(Message::Text(
                                serde_json::json!({
                                    "type": "subscribed",
                                    "channel": channel,
                                    "active_symbols": count,
                                })
                                .to_string()
                                .into(),
                            ))
                            .await;
                    }
                }
            }
            Message::Close(_) => break,
            _ => {}
        }
    }
}
