use axum::{
    extract::{Query, State},
    http::StatusCode,
    Json,
};
use chrono::{NaiveDate, Utc};
use chrono_tz::Asia::Ho_Chi_Minh;
use serde::Deserialize;
use serde_json::{json, Value};
use sqlx::Row;

use crate::{
    auth::CurrentUser,
    domain::indicators,
    AppState,
};

struct OhlcvBar {
    high: f64,
    low: f64,
    close: f64,
    volume: f64,
}

#[derive(Debug, Deserialize)]
pub struct DerivativesQuery {
    pub symbol: Option<String>,
    pub timeframe: Option<String>,
    pub limit: Option<i64>,
}

#[derive(Debug, Deserialize)]
pub struct PredictionQuery {
    pub symbol: Option<String>,
}

fn availability(available: bool, reason: &str) -> Value {
    if available {
        json!({ "available": true, "reason": Value::Null })
    } else {
        json!({ "available": false, "reason": reason })
    }
}

async fn latest_daily_close(state: &AppState, symbol: &str) -> Option<f64> {
    sqlx::query_scalar::<_, f64>(
        "SELECT close::float8 FROM stock_ohlcv_daily WHERE symbol = $1 ORDER BY trading_date DESC LIMIT 1",
    )
    .bind(symbol)
    .fetch_optional(&state.db)
    .await
    .ok()
    .flatten()
}

async fn load_daily_bars(state: &AppState, symbol: &str, limit: i64) -> Vec<OhlcvBar> {
    let rows = sqlx::query(
        r#"
        SELECT open::float8 AS open, high::float8 AS high, low::float8 AS low,
               close::float8 AS close, COALESCE(volume::float8, 0.0) AS volume
        FROM stock_ohlcv_daily
        WHERE symbol = $1
        ORDER BY trading_date DESC
        LIMIT $2
        "#,
    )
    .bind(symbol)
    .bind(limit)
    .fetch_all(&state.db)
    .await
    .unwrap_or_default();

    let mut bars: Vec<OhlcvBar> = rows
        .into_iter()
        .map(|r| OhlcvBar {
            high: r.get("high"),
            low: r.get("low"),
            close: r.get("close"),
            volume: r.get("volume"),
        })
        .collect();
    bars.reverse();
    bars
}

fn monte_carlo_histogram(current: Option<f64>, volatility: f64) -> Vec<Value> {
    let Some(curr) = current.filter(|p| *p > 0.0) else {
        return Vec::new();
    };
    let eff_vol = volatility.clamp(0.05, 0.60);
    let paths = indicators::simulate_monte_carlo_paths(curr, eff_vol, 1000);
    if paths.is_empty() {
        return Vec::new();
    }
    let low = curr * 0.93;
    let high = curr * 1.07;
    let bins = 20usize;
    let step = (high - low) / bins as f64;
    let mut counts = vec![0usize; bins];
    for p in &paths {
        let clamped = p.clamp(low, high);
        let idx = (((clamped - low) / step).floor() as usize).min(bins - 1);
        counts[idx] += 1;
    }
    let total = paths.len() as f64;
    counts
        .into_iter()
        .enumerate()
        .map(|(i, c)| {
            let mid = low + (i as f64 + 0.5) * step;
            json!({
                "price": (mid * 100.0).round() / 100.0,
                "probability": (c as f64) / total,
            })
        })
        .collect()
}

pub async fn derivatives_snapshot(
    State(state): State<AppState>,
    _user: CurrentUser,
    Query(q): Query<DerivativesQuery>,
) -> Result<Json<Value>, (StatusCode, Json<Value>)> {
    let symbol = q.symbol.unwrap_or_else(|| "VN30F1M".to_string()).to_uppercase();
    let timeframe = q.timeframe.unwrap_or_else(|| "1m".to_string());
    if !matches!(timeframe.as_str(), "1m" | "5m" | "15m") {
        return Err((
            StatusCode::UNPROCESSABLE_ENTITY,
            Json(json!({ "detail": "timeframe must be 1m, 5m, or 15m" })),
        ));
    }
    let limit = q.limit.unwrap_or(120).clamp(20, 300);

    let candle_rows = sqlx::query(
        r#"
        SELECT symbol, timestamp, timeframe,
               open::float8 AS open, high::float8 AS high,
               low::float8 AS low, close::float8 AS close,
               volume
        FROM stock_ohlcv_intraday
        WHERE symbol = $1 AND timeframe = $2
        ORDER BY timestamp DESC
        LIMIT $3
        "#,
    )
    .bind(&symbol)
    .bind(&timeframe)
    .bind(limit)
    .fetch_all(&state.db)
    .await
    .unwrap_or_default();

    let mut candles: Vec<Value> = candle_rows
        .into_iter()
        .map(|r| {
            json!({
                "symbol": r.get::<String, _>("symbol"),
                "timestamp": r.get::<chrono::DateTime<Utc>, _>("timestamp"),
                "timeframe": r.get::<String, _>("timeframe"),
                "open": r.get::<f64, _>("open"),
                "high": r.get::<f64, _>("high"),
                "low": r.get::<f64, _>("low"),
                "close": r.get::<f64, _>("close"),
                "volume": r.get::<i64, _>("volume"),
            })
        })
        .collect();
    candles.reverse();

    let futures = latest_daily_close(&state, &symbol).await;
    let spot = latest_daily_close(&state, "VN30").await;
    let daily_bars = load_daily_bars(&state, &symbol, 120).await;
    let closes: Vec<f64> = daily_bars.iter().map(|b| b.close).collect();
    let highs: Vec<f64> = daily_bars.iter().map(|b| b.high).collect();
    let lows: Vec<f64> = daily_bars.iter().map(|b| b.low).collect();
    let volumes: Vec<f64> = daily_bars.iter().map(|b| b.volume).collect();
    let rsi = indicators::compute_rsi(&closes, 14);
    let macd = indicators::compute_macd(&closes, 12, 26, 9);
    let atr = indicators::compute_atr(&highs, &lows, &closes, 14);
    let vwap = indicators::compute_vwap(&closes, &volumes);

    let tick_rows = sqlx::query(
        r#"
        SELECT interval_start, aggressive_buy_volume::float8 AS buy_vol,
               aggressive_sell_volume::float8 AS sell_vol,
               volume_delta::float8 AS delta, vwap::float8 AS vwap
        FROM tick_flow_aggregated
        WHERE symbol = $1
        ORDER BY interval_start DESC
        LIMIT $2
        "#,
    )
    .bind(&symbol)
    .bind(limit)
    .fetch_all(&state.db)
    .await
    .unwrap_or_default();

    let mut orderflow: Vec<Value> = tick_rows
        .into_iter()
        .map(|r| {
            json!({
                "time": r.get::<chrono::DateTime<Utc>, _>("interval_start"),
                "buy_volume": r.get::<f64, _>("buy_vol"),
                "sell_volume": r.get::<f64, _>("sell_vol"),
                "delta": r.get::<f64, _>("delta"),
                "vwap": r.get::<Option<f64>, _>("vwap"),
            })
        })
        .collect();
    orderflow.reverse();

    let sig = sqlx::query(
        r#"
        SELECT signal_type, action_price::float8 AS action_price,
               stop_loss::float8 AS stop_loss, take_profit::float8 AS take_profit,
               strength::float8 AS strength, metadata_info, created_at
        FROM signal_log
        WHERE symbol = $1
        ORDER BY created_at DESC
        LIMIT 1
        "#,
    )
    .bind(&symbol)
    .fetch_optional(&state.db)
    .await
    .ok()
    .flatten();

    let signal_json = sig.map(|r| {
        let meta: Value = r
            .try_get("metadata_info")
            .unwrap_or_else(|_| json!({}));
        json!({
            "direction": r.get::<String, _>("signal_type"),
            "entry": r.get::<Option<f64>, _>("action_price"),
            "stop_loss": r.get::<Option<f64>, _>("stop_loss"),
            "take_profit": r.get::<Option<f64>, _>("take_profit"),
            "trailing_stop": meta.get("trailing_stop").cloned().unwrap_or(Value::Null),
            "confidence": r.get::<Option<f64>, _>("strength"),
            "created_at": r.get::<chrono::DateTime<Utc>, _>("created_at"),
        })
    });

    let basis_value = match (futures, spot) {
        (Some(f), Some(s)) if s > 0.0 => Some(((f - s) * 100.0).round() / 100.0),
        _ => None,
    };

    let (change, change_pct, ceiling, floor) = match futures {
        Some(f) if f > 0.0 => (Some(0.0), Some(0.0), Some(f * 1.07), Some(f * 0.93)),
        _ => (None, None, None, None),
    };

    Ok(Json(json!({
        "symbol": symbol,
        "as_of": Utc::now().with_timezone(&Ho_Chi_Minh).to_rfc3339(),
        "session_phase": indicators::vn_session_phase(),
        "quote": {
            "price": futures,
            "reference": futures,
            "change": change,
            "change_percent": change_pct,
            "ceiling": ceiling,
            "floor": floor,
        },
        "basis": {
            "value": basis_value,
            "zscore": 0.0,
            "spot": spot,
        },
        "technical": {
            "vwap": vwap,
            "bollinger": macd,
            "rsi": rsi,
            "atr": atr,
        },
        "candles": candles,
        "orderflow": orderflow,
        "signal": signal_json,
        "disclaimer": "Dữ liệu phục vụ nghiên cứu và mô phỏng, không phải khuyến nghị đầu tư.",
    })))
}

pub async fn flow_radar_snapshot(
    State(state): State<AppState>,
    _user: CurrentUser,
) -> Json<Value> {
    let flows_rows = sqlx::query(
        r#"
        SELECT trading_date, symbol, foreign_net_value::float8 AS foreign_net_value,
               proprietary_net_value::float8 AS proprietary_net_value
        FROM institutional_flow
        WHERE trading_date >= CURRENT_DATE - INTERVAL '30 days'
        ORDER BY trading_date ASC
        "#,
    )
    .fetch_all(&state.db)
    .await
    .unwrap_or_default();

    let flows: Vec<Value> = flows_rows
        .iter()
        .map(|r| {
            json!({
                "trading_date": r.get::<NaiveDate, _>("trading_date"),
                "symbol": r.get::<Option<String>, _>("symbol"),
                "foreign_net_value": r.get::<Option<f64>, _>("foreign_net_value"),
                "proprietary_net_value": r.get::<Option<f64>, _>("proprietary_net_value"),
            })
        })
        .collect();

    let breadth_row = sqlx::query(
        r#"
        SELECT trading_date, exchange, advancing, declining, unchanged,
               ad_ratio::float8 AS ad_ratio
        FROM market_breadth
        WHERE exchange = 'HOSE'
        ORDER BY trading_date DESC
        LIMIT 1
        "#,
    )
    .fetch_optional(&state.db)
    .await
    .ok()
    .flatten();

    let breadth_json = breadth_row.as_ref().map(|r| {
        json!({
            "trading_date": r.get::<NaiveDate, _>("trading_date"),
            "exchange": r.get::<String, _>("exchange"),
            "advancing": r.get::<i32, _>("advancing"),
            "declining": r.get::<i32, _>("declining"),
            "unchanged": r.get::<i32, _>("unchanged"),
            "ad_ratio": r.get::<Option<f64>, _>("ad_ratio"),
        })
    });

    let macro_rows = sqlx::query(
        r#"
        SELECT recorded_date, indicator_name, value::float8 AS value, unit
        FROM macro_indicator
        ORDER BY recorded_date DESC
        LIMIT 20
        "#,
    )
    .fetch_all(&state.db)
    .await
    .unwrap_or_default();

    let macro_json: Vec<Value> = macro_rows
        .iter()
        .map(|r| {
            json!({
                "recorded_date": r.get::<NaiveDate, _>("recorded_date"),
                "indicator_name": r.get::<String, _>("indicator_name"),
                "value": r.get::<f64, _>("value"),
                "unit": r.get::<Option<String>, _>("unit"),
            })
        })
        .collect();

    let net_foreign: f64 = flows_rows
        .iter()
        .filter_map(|r| r.get::<Option<f64>, _>("foreign_net_value"))
        .sum();
    let net_prop: f64 = flows_rows
        .iter()
        .filter_map(|r| r.get::<Option<f64>, _>("proprietary_net_value"))
        .sum();
    let ad_ratio = breadth_row
        .as_ref()
        .and_then(|r| r.get::<Option<f64>, _>("ad_ratio"))
        .unwrap_or(1.0);

    Json(json!({
        "as_of": Utc::now().with_timezone(&Ho_Chi_Minh).to_rfc3339(),
        "engine": {
            "foreign_net_value": net_foreign,
            "proprietary_net_value": net_prop,
            "advance_decline_ratio": ad_ratio,
        },
        "flows": flows,
        "breadth": breadth_json,
        "macro": macro_json,
        "availability": {
            "flows": availability(!flows_rows.is_empty(), "Chưa có dữ liệu dòng tiền tổ chức"),
            "breadth": availability(breadth_row.is_some(), "Chưa có dữ liệu độ rộng HOSE"),
            "macro": availability(!macro_rows.is_empty(), "Chưa có dữ liệu tỷ giá hoặc vàng"),
        },
    }))
}

pub async fn prediction_snapshot(
    State(state): State<AppState>,
    _user: CurrentUser,
    Query(q): Query<PredictionQuery>,
) -> Json<Value> {
    let symbol = q.symbol.unwrap_or_else(|| "VN30F1M".to_string()).to_uppercase();
    let current = latest_daily_close(&state, &symbol).await;
    let bars = load_daily_bars(&state, &symbol, 60).await;
    let closes: Vec<f64> = bars.iter().map(|b| b.close).collect();
    let hv = indicators::compute_historical_volatility(&closes, 20);

    let (has_mc, p10, p50, p90) = match current.filter(|p| *p > 0.0) {
        Some(curr) => {
            let mut paths = indicators::simulate_monte_carlo_paths(curr, hv, 1000);
            paths.sort_by(|a, b| a.total_cmp(b));
            if paths.is_empty() {
                (false, None, None, None)
            } else {
                let n = paths.len();
                (
                    true,
                    Some(paths[(n as f64 * 0.05) as usize]),
                    Some(paths[(n as f64 * 0.50) as usize]),
                    Some(paths[((n as f64 * 0.95) as usize).min(n - 1)]),
                )
            }
        }
        None => (false, None, None, None),
    };

    let ledger_rows = sqlx::query(
        r#"
        SELECT id, symbol, horizon, predicted_at, predicted_value::float8 AS predicted_value,
               predicted_direction, actual_value::float8 AS actual_value,
               actual_direction, status, model_version
        FROM forecast_journal
        WHERE symbol = $1
        ORDER BY predicted_at DESC
        LIMIT 50
        "#,
    )
    .bind(&symbol)
    .fetch_all(&state.db)
    .await
    .unwrap_or_default();

    let ledger: Vec<Value> = ledger_rows
        .into_iter()
        .map(|r| {
            json!({
                "id": r.get::<uuid::Uuid, _>("id"),
                "symbol": r.get::<String, _>("symbol"),
                "horizon": r.get::<String, _>("horizon"),
                "predicted_at": r.get::<chrono::DateTime<Utc>, _>("predicted_at"),
                "predicted_value": r.get::<Option<f64>, _>("predicted_value"),
                "predicted_direction": r.get::<String, _>("predicted_direction"),
                "actual_value": r.get::<Option<f64>, _>("actual_value"),
                "actual_direction": r.get::<Option<String>, _>("actual_direction"),
                "status": r.get::<String, _>("status"),
                "model_version": r.get::<String, _>("model_version"),
            })
        })
        .collect();

    Json(json!({
        "symbol": symbol,
        "as_of": Utc::now().with_timezone(&Ho_Chi_Minh).to_rfc3339(),
        "current_price": current,
        "price_limits": {
            "floor": current.map(|c| c * 0.93),
            "ceiling": current.map(|c| c * 1.07),
        },
        "atc": {"available": false, "reason": "ATC imbalance feed chưa được persisted"},
        "monte_carlo": {
            "available": has_mc,
            "simulations": 10000,
            "p10": p10,
            "p50": p50,
            "p90": p90,
            "histogram": monte_carlo_histogram(current, hv),
            "reason": if has_mc { Value::Null } else { json!("Chưa có kết quả mô phỏng") },
        },
        "ledger": ledger,
        "disclaimer": "Dải xác suất chỉ phục vụ nghiên cứu mô phỏng và không bảo đảm kết quả thực tế.",
    }))
}
