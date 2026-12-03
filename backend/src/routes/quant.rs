use axum::{
    extract::{Path, Query, State},
    http::StatusCode,
    response::IntoResponse,
    Json,
};
use chrono::{NaiveDate, Timelike, Utc};
use chrono_tz::Asia::Ho_Chi_Minh;
use serde::{Deserialize, Serialize};
use uuid::Uuid;

use crate::{
    auth::CurrentUser,
    domain::indicators::{
        compute_atr, compute_bollinger_bands, compute_camarilla_pivots,
        compute_historical_volatility, compute_macd, compute_parkinson_volatility, compute_rsi,
        compute_vwap, mean, predict_atc, py_round, simulate_monte_carlo, stdev_sample,
    },
    AppState,
};

#[derive(Debug, sqlx::FromRow)]
struct OhlcvBar {
    high: f64,
    low: f64,
    close: f64,
    volume: i64,
}

#[derive(Debug, Deserialize)]
pub struct SymbolQuery {
    pub symbol: Option<String>,
}

#[derive(Debug, Deserialize)]
pub struct EnsembleWeightsUpdate {
    pub w1: f64,
    pub w2: f64,
    pub w3: f64,
}

#[derive(Debug, Serialize, sqlx::FromRow)]
pub struct ForecastRow {
    pub id: Uuid,
    pub symbol: String,
    pub horizon: String,
    pub predicted_at: chrono::DateTime<Utc>,
    pub predicted_value: Option<f64>,
    pub predicted_direction: String,
    pub predicted_probability: Option<f64>,
    pub predicted_price_low: Option<f64>,
    pub predicted_price_high: Option<f64>,
    pub engine_weights: serde_json::Value,
    pub model_version: String,
    pub parameter_snapshot: serde_json::Value,
    pub actual_value: Option<f64>,
    pub actual_direction: Option<String>,
    pub realized_at: Option<chrono::DateTime<Utc>>,
    pub error: Option<f64>,
    pub score: Option<f64>,
    pub directional_correct: Option<bool>,
    pub brier_score: Option<f64>,
    pub absolute_error: Option<f64>,
    pub status: String,
    pub created_at: chrono::DateTime<Utc>,
    pub updated_at: chrono::DateTime<Utc>,
}

#[derive(Debug, Deserialize)]
pub struct ForecastListQuery {
    pub symbol: Option<String>,
    pub horizon: Option<String>,
    pub status: Option<String>,
    pub model_version: Option<String>,
    pub limit: Option<i64>,
    pub page: Option<i64>,
    pub page_size: Option<i64>,
}

fn current_session_phase() -> &'static str {
    let vn = Utc::now().with_timezone(&Ho_Chi_Minh);
    let mins = vn.hour() * 60 + vn.minute();
    if mins < 8 * 60 + 45 {
        "PRE_OPEN"
    } else if mins < 9 * 60 {
        "ATO"
    } else if mins < 11 * 60 + 30 {
        "MORNING_CONTINUOUS"
    } else if mins < 13 * 60 {
        "MIDDAY_INTERMISSION"
    } else if mins < 14 * 60 + 30 {
        "AFTERNOON_CONTINUOUS"
    } else if mins < 14 * 60 + 45 {
        "ATC"
    } else {
        "POST_MARKET"
    }
}

pub async fn get_engine1_technical(
    State(state): State<AppState>,
    CurrentUser(_user): CurrentUser,
    Path(symbol): Path<String>,
) -> impl IntoResponse {
    let sym = symbol.trim().to_uppercase();
    let bars = sqlx::query_as::<_, OhlcvBar>(
        r#"SELECT high, low, close, volume FROM stock_ohlcv_daily
           WHERE symbol = $1 ORDER BY trading_date DESC LIMIT 120"#,
    )
    .bind(&sym)
    .fetch_all(&state.db)
    .await
    .unwrap_or_default();

    let mut ordered = bars;
    ordered.reverse();
    let closes: Vec<f64> = ordered.iter().map(|b| b.close).collect();
    let highs: Vec<f64> = ordered.iter().map(|b| b.high).collect();
    let lows: Vec<f64> = ordered.iter().map(|b| b.low).collect();
    let volumes: Vec<f64> = ordered.iter().map(|b| b.volume as f64).collect();

    let rsi = compute_rsi(&closes, 14);
    let macd = compute_macd(&closes, 12, 26, 9);
    let bb = compute_bollinger_bands(&closes, 20, 2.0);
    let atr = compute_atr(&highs, &lows, &closes, 14);
    let vwap = compute_vwap(&closes, &volumes);
    let pivots = if let Some(last) = ordered.last() {
        compute_camarilla_pivots(last.high, last.low, last.close)
    } else {
        compute_camarilla_pivots(0.0, 0.0, 0.0)
    };

    let mut score = 0.0_f64;
    if let Some(r) = rsi {
        if r > 60.0 {
            score += 0.25;
        } else if r < 40.0 {
            score -= 0.25;
        }
    }
    if let Some(hist) = macd.get("hist").and_then(|v| v.as_f64()) {
        if hist > 0.0 {
            score += 0.35;
        } else if hist < 0.0 {
            score -= 0.35;
        }
    }

    (
        StatusCode::OK,
        Json(serde_json::json!({
            "symbol": sym,
            "as_of": Utc::now().with_timezone(&Ho_Chi_Minh).to_rfc3339(),
            "rsi_14": rsi,
            "macd": macd,
            "bollinger_bands": bb,
            "atr_14": atr,
            "vwap": vwap,
            "camarilla_pivots": pivots,
            "engine1_score": py_round(score.clamp(-1.0, 1.0), 4),
            "order_imbalance": 0.0,
        })),
    )
        .into_response()
}

pub async fn get_engine2_flow_liquidity(
    State(state): State<AppState>,
    CurrentUser(_user): CurrentUser,
) -> impl IntoResponse {
    #[derive(sqlx::FromRow)]
    struct FlowRow {
        foreign_net_value: Option<f64>,
        prop_net_value: Option<f64>,
    }
    let flows = sqlx::query_as::<_, FlowRow>(
        r#"SELECT foreign_net_value, prop_net_value FROM institutional_flow
           ORDER BY trading_date DESC LIMIT 20"#,
    )
    .fetch_all(&state.db)
    .await
    .unwrap_or_default();

    let latest_fii = flows.first().and_then(|f| f.foreign_net_value).unwrap_or(0.0);
    let latest_prop = flows.first().and_then(|f| f.prop_net_value).unwrap_or(0.0);
    let net_total = latest_fii + latest_prop;
    let score = (net_total / 1_000_000_000.0 / 500.0).clamp(-1.0, 1.0);

    (
        StatusCode::OK,
        Json(serde_json::json!({
            "as_of": Utc::now().with_timezone(&Ho_Chi_Minh).to_rfc3339(),
            "foreign_net_value": latest_fii,
            "prop_net_value": latest_prop,
            "engine2_score": py_round(score, 4),
            "t2_pressure": 0.0,
        })),
    )
        .into_response()
}

async fn build_engine3_payload(db: &sqlx::PgPool, sym: &str) -> serde_json::Value {
    let deriv_bars = sqlx::query_as::<_, OhlcvBar>(
        r#"SELECT high, low, close, volume FROM stock_ohlcv_daily
           WHERE symbol = $1 ORDER BY trading_date DESC LIMIT 90"#,
    )
    .bind(sym)
    .fetch_all(db)
    .await
    .unwrap_or_default();

    let mut ordered = deriv_bars;
    ordered.reverse();
    let closes: Vec<f64> = ordered.iter().map(|b| b.close).collect();
    let highs: Vec<f64> = ordered.iter().map(|b| b.high).collect();
    let lows: Vec<f64> = ordered.iter().map(|b| b.low).collect();

    let hv = compute_historical_volatility(&closes, 252);
    let pv = compute_parkinson_volatility(&highs, &lows, 252);
    let latest_deriv = closes.last().copied().unwrap_or(0.0);

    let spot_close: f64 = sqlx::query_scalar::<_, Option<f64>>(
        r#"SELECT close FROM stock_ohlcv_daily WHERE symbol = 'VN30' ORDER BY trading_date DESC LIMIT 1"#,
    )
    .fetch_optional(db)
    .await
    .ok()
    .flatten()
    .flatten()
    .unwrap_or(latest_deriv);

    let basis = if latest_deriv > 0.0 && spot_close > 0.0 {
        py_round(latest_deriv - spot_close, 2)
    } else {
        0.0
    };
    let basis_z = py_round((basis / 5.0).clamp(-3.0, 3.0), 4);
    let mc = simulate_monte_carlo(latest_deriv, if hv > 0.0 { hv } else { 0.20 }, 1000);
    let vol_avg = if closes.len() >= 2 {
        let rets: Vec<f64> = closes.windows(2).map(|w| (w[1] - w[0]) / w[0].max(1e-9)).collect();
        stdev_sample(&rets)
    } else {
        0.0
    };

    serde_json::json!({
        "symbol": sym,
        "as_of": Utc::now().with_timezone(&Ho_Chi_Minh).to_rfc3339(),
        "session_phase": current_session_phase(),
        "current_price": latest_deriv,
        "spot_price": spot_close,
        "basis": basis,
        "basis_zscore": basis_z,
        "historical_vol": hv,
        "parkinson_vol": pv,
        "daily_return_std": py_round(vol_avg, 6),
        "monte_carlo_targets": mc,
        "engine3_score": py_round((-basis_z / 3.0).clamp(-1.0, 1.0), 4),
    })
}

pub async fn get_engine3_basis_volatility(
    State(state): State<AppState>,
    CurrentUser(_user): CurrentUser,
    Query(q): Query<SymbolQuery>,
) -> impl IntoResponse {
    let sym = q.symbol.unwrap_or_else(|| "VN30F1M".to_string()).trim().to_uppercase();
    let payload = build_engine3_payload(&state.db, &sym).await;
    (StatusCode::OK, Json(payload)).into_response()
}

pub async fn get_atc_forecast(
    State(state): State<AppState>,
    CurrentUser(_user): CurrentUser,
    Query(q): Query<SymbolQuery>,
) -> impl IntoResponse {
    let sym = q.symbol.unwrap_or_else(|| "VN30F1M".to_string()).trim().to_uppercase();
    let e3 = build_engine3_payload(&state.db, &sym).await;
    let current_p = e3.get("current_price").and_then(|v| v.as_f64()).unwrap_or(0.0);
    let basis_z = e3.get("basis_zscore").and_then(|v| v.as_f64()).unwrap_or(0.0);
    let hv = e3.get("historical_vol").and_then(|v| v.as_f64()).unwrap_or(0.15);
    let atc = predict_atc(current_p, basis_z, 0.0, 0.0, 0.0, if hv > 0.0 { hv } else { 0.15 });

    let mut out = serde_json::Map::new();
    out.insert("symbol".to_string(), serde_json::json!(sym));
    out.insert("as_of".to_string(), e3.get("as_of").cloned().unwrap_or_default());
    out.insert(
        "session_phase".to_string(),
        e3.get("session_phase").cloned().unwrap_or_default(),
    );
    out.insert("basis_zscore".to_string(), serde_json::json!(basis_z));
    if let Some(map) = atc.as_object() {
        for (k, v) in map {
            out.insert(k.clone(), v.clone());
        }
    }
    out.insert(
        "disclaimer".to_string(),
        serde_json::json!(
            "CẢNH BÁO RỦI RO (RULE 4): Dự báo mang tính chất nghiên cứu định lượng mô phỏng, không cấu thành lời khuyên đầu tư hay khuyến nghị giao dịch."
        ),
    );
    (StatusCode::OK, Json(serde_json::Value::Object(out))).into_response()
}

pub async fn get_next_day_forecast(
    State(state): State<AppState>,
    CurrentUser(_user): CurrentUser,
    Query(q): Query<SymbolQuery>,
) -> impl IntoResponse {
    let sym = q.symbol.unwrap_or_else(|| "VN30F1M".to_string()).trim().to_uppercase();
    let e3 = build_engine3_payload(&state.db, &sym).await;
    (
        StatusCode::OK,
        Json(serde_json::json!({
            "symbol": sym,
            "as_of": e3.get("as_of"),
            "historical_vol": e3.get("historical_vol"),
            "parkinson_vol": e3.get("parkinson_vol"),
            "monte_carlo_targets": e3.get("monte_carlo_targets"),
            "price_limit_band": "±7.0% (Quy chuẩn biên độ trần/sàn HOSE & Phái sinh)",
            "disclaimer": "CẢNH BÁO RỦI RO (RULE 4): Dải phân phối mô phỏng Monte Carlo chỉ có giá trị tham khảo trong môi trường paper trading, không bảo đảm kết quả thực tế.",
        })),
    )
        .into_response()
}

pub async fn get_ensemble_weights(
    State(state): State<AppState>,
    CurrentUser(_user): CurrentUser,
) -> impl IntoResponse {
    let custom = *state.custom_weights.read().await;
    let (w1, w2, w3) = custom.unwrap_or((0.33, 0.33, 0.34));
    (
        StatusCode::OK,
        Json(serde_json::json!({
            "session_phase": current_session_phase(),
            "w1": w1,
            "w2": w2,
            "w3": w3,
            "is_custom_override": custom.is_some(),
        })),
    )
        .into_response()
}

pub async fn update_ensemble_weights(
    State(state): State<AppState>,
    CurrentUser(user): CurrentUser,
    Json(body): Json<EnsembleWeightsUpdate>,
) -> impl IntoResponse {
    if !user.is_superuser {
        return (
            StatusCode::FORBIDDEN,
            Json(serde_json::json!({ "detail": "Không đủ quyền hạn thực hiện thao tác" })),
        )
            .into_response();
    }
    *state.custom_weights.write().await = Some((body.w1, body.w2, body.w3));
    (
        StatusCode::OK,
        Json(serde_json::json!({
            "session_phase": current_session_phase(),
            "w1": body.w1,
            "w2": body.w2,
            "w3": body.w3,
            "is_custom_override": true,
        })),
    )
        .into_response()
}

pub async fn list_forecasts(
    State(state): State<AppState>,
    CurrentUser(_user): CurrentUser,
    Query(q): Query<ForecastListQuery>,
) -> impl IntoResponse {
    let page = q.page.unwrap_or(1).max(1);
    let eff_size = q.page_size.or(q.limit).unwrap_or(50).clamp(1, 500);
    let offset = (page - 1) * eff_size;

    let rows = sqlx::query_as::<_, ForecastRow>(
        r#"SELECT id, symbol, horizon, predicted_at, predicted_value, predicted_direction,
                  predicted_probability, predicted_price_low, predicted_price_high,
                  engine_weights, model_version, parameter_snapshot, actual_value,
                  actual_direction, realized_at, error, score, directional_correct,
                  brier_score, absolute_error, status::text, created_at, updated_at
           FROM forecast_journal
           WHERE ($1::text IS NULL OR symbol = $1)
             AND ($2::text IS NULL OR horizon = $2)
             AND ($3::text IS NULL OR status::text = $3)
             AND ($4::text IS NULL OR model_version = $4)
           ORDER BY predicted_at DESC
           OFFSET $5 LIMIT $6"#,
    )
    .bind(&q.symbol)
    .bind(&q.horizon)
    .bind(&q.status)
    .bind(&q.model_version)
    .bind(offset)
    .bind(eff_size)
    .fetch_all(&state.db)
    .await;

    match rows {
        Ok(items) => {
            if q.page_size.is_none() && page == 1 {
                (StatusCode::OK, Json(items)).into_response()
            } else {
                let total = items.len();
                (
                    StatusCode::OK,
                    Json(serde_json::json!({
                        "items": items,
                        "page": page,
                        "page_size": eff_size,
                        "total": total,
                    })),
                )
                    .into_response()
            }
        }
        Err(e) => (
            StatusCode::INTERNAL_SERVER_ERROR,
            Json(serde_json::json!({ "detail": format!("Database error: {e}") })),
        )
            .into_response(),
    }
}

pub async fn aggregate_forecasts(
    State(state): State<AppState>,
    CurrentUser(_user): CurrentUser,
    Query(q): Query<ForecastListQuery>,
) -> impl IntoResponse {
    #[derive(sqlx::FromRow)]
    struct ScoredRow {
        absolute_error: Option<f64>,
        directional_correct: Option<bool>,
        brier_score: Option<f64>,
    }
    let rows = sqlx::query_as::<_, ScoredRow>(
        r#"SELECT absolute_error, directional_correct, brier_score
           FROM forecast_journal
           WHERE status::text = 'scored'
             AND ($1::text IS NULL OR symbol = $1)
             AND ($2::text IS NULL OR horizon = $2)
             AND ($3::text IS NULL OR model_version = $3)"#,
    )
    .bind(&q.symbol)
    .bind(&q.horizon)
    .bind(&q.model_version)
    .fetch_all(&state.db)
    .await
    .unwrap_or_default();

    let count = rows.len();
    let aes: Vec<f64> = rows.iter().filter_map(|r| r.absolute_error).collect();
    let dirs: Vec<f64> = rows
        .iter()
        .filter_map(|r| r.directional_correct.map(|b| if b { 1.0 } else { 0.0 }))
        .collect();
    let briers: Vec<f64> = rows.iter().filter_map(|r| r.brier_score).collect();

    (
        StatusCode::OK,
        Json(serde_json::json!({
            "count": count,
            "mae": if aes.is_empty() { None } else { Some(py_round(mean(&aes), 6)) },
            "directional_accuracy": if dirs.is_empty() { None } else { Some(py_round(mean(&dirs), 4)) },
            "brier_score": if briers.is_empty() { None } else { Some(py_round(mean(&briers), 6)) },
            "symbol": q.symbol,
            "horizon": q.horizon,
            "model_version": q.model_version,
        })),
    )
        .into_response()
}

pub async fn get_forecast_by_id(
    State(state): State<AppState>,
    CurrentUser(_user): CurrentUser,
    Path(id): Path<Uuid>,
) -> impl IntoResponse {
    match sqlx::query_as::<_, ForecastRow>(
        r#"SELECT id, symbol, horizon, predicted_at, predicted_value, predicted_direction,
                  predicted_probability, predicted_price_low, predicted_price_high,
                  engine_weights, model_version, parameter_snapshot, actual_value,
                  actual_direction, realized_at, error, score, directional_correct,
                  brier_score, absolute_error, status::text, created_at, updated_at
           FROM forecast_journal WHERE id = $1"#,
    )
    .bind(id)
    .fetch_optional(&state.db)
    .await
    {
        Ok(Some(row)) => (StatusCode::OK, Json(row)).into_response(),
        Ok(None) => (
            StatusCode::NOT_FOUND,
            Json(serde_json::json!({ "detail": "Forecast not found" })),
        )
            .into_response(),
        Err(e) => (
            StatusCode::INTERNAL_SERVER_ERROR,
            Json(serde_json::json!({ "detail": format!("Database error: {e}") })),
        )
            .into_response(),
    }
}

#[derive(Debug, Deserialize)]
pub struct EnsembleSignalRequest {
    pub symbol: Option<String>,
    pub horizon: Option<String>,
}

#[derive(Debug, Deserialize)]
pub struct ForecastCreatePayload {
    pub symbol: String,
    pub predicted_at: chrono::DateTime<Utc>,
    pub model_version: String,
    pub horizon: Option<String>,
    pub predicted_value: Option<f64>,
    pub predicted_direction: Option<String>,
    pub predicted_probability: Option<f64>,
    pub predicted_price_low: Option<f64>,
    pub predicted_price_high: Option<f64>,
    pub engine_weights: Option<serde_json::Value>,
    pub parameter_snapshot: Option<serde_json::Value>,
}

#[derive(Debug, Deserialize)]
pub struct ForecastResolvePayload {
    pub actual_value: Option<f64>,
    pub actual_direction: Option<String>,
    pub realized_at: Option<chrono::DateTime<Utc>>,
}

pub async fn compute_ensemble_signal(
    State(state): State<AppState>,
    CurrentUser(_user): CurrentUser,
    Json(payload): Json<EnsembleSignalRequest>,
) -> impl IntoResponse {
    let symbol = payload
        .symbol
        .unwrap_or_else(|| "VN30F1M".to_string())
        .trim()
        .to_uppercase();
    let horizon = payload.horizon.unwrap_or_else(|| "T_PLUS_1".to_string());

    let bars = sqlx::query_as::<_, OhlcvBar>(
        r#"SELECT high, low, close, volume FROM stock_ohlcv_daily
           WHERE symbol = $1 ORDER BY trading_date DESC LIMIT 120"#,
    )
    .bind(&symbol)
    .fetch_all(&state.db)
    .await
    .unwrap_or_default();

    let mut ordered = bars;
    ordered.reverse();
    let closes: Vec<f64> = ordered.iter().map(|b| b.close).collect();
    let highs: Vec<f64> = ordered.iter().map(|b| b.high).collect();
    let lows: Vec<f64> = ordered.iter().map(|b| b.low).collect();

    let latest_close = closes.last().copied().unwrap_or(0.0);
    let rsi = compute_rsi(&closes, 14).unwrap_or(50.0);
    let atr = compute_atr(&highs, &lows, &closes, 14).unwrap_or(latest_close * 0.01);

    let e1_score = if rsi > 60.0 {
        0.5
    } else if rsi < 40.0 {
        -0.5
    } else {
        (rsi - 50.0) / 50.0
    };
    let e2_score = 0.0_f64;
    let e3_score = 0.0_f64;

    let (w1, w2, w3) = (*state.custom_weights.read().await).unwrap_or((0.4, 0.3, 0.3));
    let composite = (w1 * e1_score + w2 * e2_score + w3 * e3_score).clamp(-1.0, 1.0);
    let direction = if composite > 0.15 {
        "BULLISH"
    } else if composite < -0.15 {
        "BEARISH"
    } else {
        "NEUTRAL"
    };
    let signal_type = if composite > 0.15 {
        "LONG"
    } else if composite < -0.15 {
        "SHORT"
    } else {
        "HOLD"
    };

    let stop_loss = if latest_close > 0.0 {
        if signal_type == "LONG" {
            Some(py_round(latest_close - 1.5 * atr, 2))
        } else if signal_type == "SHORT" {
            Some(py_round(latest_close + 1.5 * atr, 2))
        } else {
            None
        }
    } else {
        None
    };
    let take_profit = if latest_close > 0.0 {
        if signal_type == "LONG" {
            Some(py_round(latest_close + 2.5 * atr, 2))
        } else if signal_type == "SHORT" {
            Some(py_round(latest_close - 2.5 * atr, 2))
        } else {
            None
        }
    } else {
        None
    };

    let now = Utc::now();
    let forecast_id = Uuid::new_v4();
    let weights_json = serde_json::json!({ "w1": w1, "w2": w2, "w3": w3 });
    let snapshot_json = serde_json::json!({
        "engine_forecasts": {
            "engine1": e1_score,
            "engine2": e2_score,
            "engine3": e3_score,
        },
        "rsi": rsi,
        "atr": atr,
    });
    let prob = py_round((0.5 + composite.abs() * 0.4).clamp(0.0, 1.0), 4);

    let _ = sqlx::query(
        r#"INSERT INTO forecast_journal (
               id, symbol, horizon, predicted_at, predicted_value, predicted_direction,
               predicted_probability, engine_weights, model_version, parameter_snapshot,
               status, created_at, updated_at
           ) VALUES ($1, $2, $3, $4, $5, $6, $7, $8, $9, $10, 'pending', $4, $4)"#,
    )
    .bind(forecast_id)
    .bind(&symbol)
    .bind(&horizon)
    .bind(now)
    .bind(if latest_close > 0.0 { Some(latest_close) } else { None })
    .bind(direction)
    .bind(prob)
    .bind(&weights_json)
    .bind("rust-ensemble-v1")
    .bind(&snapshot_json)
    .execute(&state.db)
    .await;

    let _ = sqlx::query(
        r#"INSERT INTO signal_log (
               id, symbol, signal_type, strength, action_price, stop_loss, take_profit,
               metadata_info, created_at
           ) VALUES ($1, $2, $3, $4, $5, $6, $7, $8, $9)"#,
    )
    .bind(Uuid::new_v4())
    .bind(&symbol)
    .bind(signal_type)
    .bind(py_round(composite.abs(), 4))
    .bind(if latest_close > 0.0 { Some(latest_close) } else { None })
    .bind(stop_loss)
    .bind(take_profit)
    .bind(serde_json::json!({ "forecast_id": forecast_id }))
    .bind(now)
    .execute(&state.db)
    .await;

    (
        StatusCode::OK,
        Json(serde_json::json!({
            "forecast_id": forecast_id,
            "symbol": symbol,
            "horizon": horizon,
            "signal": signal_type,
            "direction": direction,
            "composite_score": py_round(composite, 4),
            "confidence": prob,
            "action_price": if latest_close > 0.0 { Some(latest_close) } else { None },
            "stop_loss": stop_loss,
            "take_profit": take_profit,
            "weights": weights_json,
            "predicted_at": now,
            "disclaimer": "CẢNH BÁO RỦI RO (RULE 4): Tín hiệu chỉ phục vụ nghiên cứu và mô phỏng, không phải khuyến nghị đầu tư.",
        })),
    )
        .into_response()
}

pub async fn create_forecast(
    State(state): State<AppState>,
    CurrentUser(user): CurrentUser,
    Json(payload): Json<ForecastCreatePayload>,
) -> impl IntoResponse {
    if !user.is_superuser {
        return (
            StatusCode::FORBIDDEN,
            Json(serde_json::json!({ "detail": "Not enough privileges" })),
        )
            .into_response();
    }
    let now = Utc::now();
    if payload.predicted_at > now + chrono::Duration::seconds(2) {
        return (
            StatusCode::UNPROCESSABLE_ENTITY,
            Json(serde_json::json!({ "detail": "predicted_at cannot be in the future (look-ahead violation)" })),
        )
            .into_response();
    }
    if let Some(p) = payload.predicted_probability
        && !(0.0..=1.0).contains(&p)
    {
        return (
            StatusCode::UNPROCESSABLE_ENTITY,
            Json(serde_json::json!({ "detail": "predicted_probability must be between 0 and 1" })),
        )
            .into_response();
    }
    let horizon = payload.horizon.unwrap_or_else(|| "T_PLUS_1".to_string());
    let direction = payload
        .predicted_direction
        .unwrap_or_else(|| "NEUTRAL".to_string());
    let weights = payload.engine_weights.unwrap_or_else(|| serde_json::json!({}));
    let snapshot = payload
        .parameter_snapshot
        .unwrap_or_else(|| serde_json::json!({}));
    let id = Uuid::new_v4();

    match sqlx::query_as::<_, ForecastRow>(
        r#"INSERT INTO forecast_journal (
               id, symbol, horizon, predicted_at, predicted_value, predicted_direction,
               predicted_probability, predicted_price_low, predicted_price_high,
               engine_weights, model_version, parameter_snapshot, status, created_at, updated_at
           ) VALUES ($1, $2, $3, $4, $5, $6, $7, $8, $9, $10, $11, $12, 'pending', $13, $13)
           RETURNING id, symbol, horizon, predicted_at, predicted_value, predicted_direction,
                     predicted_probability, predicted_price_low, predicted_price_high,
                     engine_weights, model_version, parameter_snapshot, actual_value,
                     actual_direction, realized_at, error, score, directional_correct,
                     brier_score, absolute_error, status::text, created_at, updated_at"#,
    )
    .bind(id)
    .bind(payload.symbol.trim().to_uppercase())
    .bind(horizon)
    .bind(payload.predicted_at)
    .bind(payload.predicted_value)
    .bind(direction)
    .bind(payload.predicted_probability)
    .bind(payload.predicted_price_low)
    .bind(payload.predicted_price_high)
    .bind(weights)
    .bind(payload.model_version)
    .bind(snapshot)
    .bind(now)
    .fetch_one(&state.db)
    .await
    {
        Ok(row) => (StatusCode::OK, Json(row)).into_response(),
        Err(e) => (
            StatusCode::UNPROCESSABLE_ENTITY,
            Json(serde_json::json!({ "detail": format!("Failed to record forecast: {e}") })),
        )
            .into_response(),
    }
}

pub async fn resolve_forecast(
    State(state): State<AppState>,
    CurrentUser(user): CurrentUser,
    Path(id): Path<Uuid>,
    Json(payload): Json<ForecastResolvePayload>,
) -> impl IntoResponse {
    if !user.is_superuser {
        return (
            StatusCode::FORBIDDEN,
            Json(serde_json::json!({ "detail": "Not enough privileges" })),
        )
            .into_response();
    }
    let now = Utc::now();
    let realized_at = payload.realized_at.unwrap_or(now);

    match sqlx::query_as::<_, ForecastRow>(
        r#"UPDATE forecast_journal
           SET actual_value = COALESCE($2, actual_value),
               actual_direction = COALESCE($3, actual_direction),
               realized_at = $4,
               status = 'resolved',
               updated_at = $5
           WHERE id = $1
           RETURNING id, symbol, horizon, predicted_at, predicted_value, predicted_direction,
                     predicted_probability, predicted_price_low, predicted_price_high,
                     engine_weights, model_version, parameter_snapshot, actual_value,
                     actual_direction, realized_at, error, score, directional_correct,
                     brier_score, absolute_error, status::text, created_at, updated_at"#,
    )
    .bind(id)
    .bind(payload.actual_value)
    .bind(payload.actual_direction)
    .bind(realized_at)
    .bind(now)
    .fetch_optional(&state.db)
    .await
    {
        Ok(Some(row)) => (StatusCode::OK, Json(row)).into_response(),
        Ok(None) => (
            StatusCode::NOT_FOUND,
            Json(serde_json::json!({ "detail": "Forecast not found" })),
        )
            .into_response(),
        Err(e) => (
            StatusCode::UNPROCESSABLE_ENTITY,
            Json(serde_json::json!({ "detail": format!("Failed to resolve forecast: {e}") })),
        )
            .into_response(),
    }
}

pub async fn score_forecast(
    State(state): State<AppState>,
    CurrentUser(user): CurrentUser,
    Path(id): Path<Uuid>,
) -> impl IntoResponse {
    if !user.is_superuser {
        return (
            StatusCode::FORBIDDEN,
            Json(serde_json::json!({ "detail": "Not enough privileges" })),
        )
            .into_response();
    }

    let existing = sqlx::query_as::<_, ForecastRow>(
        r#"SELECT id, symbol, horizon, predicted_at, predicted_value, predicted_direction,
                  predicted_probability, predicted_price_low, predicted_price_high,
                  engine_weights, model_version, parameter_snapshot, actual_value,
                  actual_direction, realized_at, error, score, directional_correct,
                  brier_score, absolute_error, status::text, created_at, updated_at
           FROM forecast_journal WHERE id = $1"#,
    )
    .bind(id)
    .fetch_optional(&state.db)
    .await;

    let entry = match existing {
        Ok(Some(row)) => row,
        Ok(None) => {
            return (
                StatusCode::NOT_FOUND,
                Json(serde_json::json!({ "detail": "Forecast not found" })),
            )
                .into_response()
        }
        Err(e) => {
            return (
                StatusCode::INTERNAL_SERVER_ERROR,
                Json(serde_json::json!({ "detail": e.to_string() })),
            )
                .into_response()
        }
    };

    let err = match (entry.actual_value, entry.predicted_value) {
        (Some(a), Some(p)) => Some(py_round(a - p, 6)),
        _ => None,
    };
    let abs_err = err.map(|v| py_round(v.abs(), 6));
    let dir_correct = entry
        .actual_direction
        .as_ref()
        .map(|a| a.eq_ignore_ascii_case(&entry.predicted_direction));
    let brier = match (entry.predicted_probability, dir_correct) {
        (Some(p), Some(ok)) => {
            let outcome = if ok { 1.0 } else { 0.0 };
            Some(py_round((p - outcome).powi(2), 6))
        }
        _ => None,
    };
    let score = dir_correct.map(|ok| if ok { 1.0 } else { 0.0 });
    let now = Utc::now();

    match sqlx::query_as::<_, ForecastRow>(
        r#"UPDATE forecast_journal
           SET error = $2,
               absolute_error = $3,
               directional_correct = $4,
               brier_score = $5,
               score = $6,
               status = 'scored',
               updated_at = $7
           WHERE id = $1
           RETURNING id, symbol, horizon, predicted_at, predicted_value, predicted_direction,
                     predicted_probability, predicted_price_low, predicted_price_high,
                     engine_weights, model_version, parameter_snapshot, actual_value,
                     actual_direction, realized_at, error, score, directional_correct,
                     brier_score, absolute_error, status::text, created_at, updated_at"#,
    )
    .bind(id)
    .bind(err)
    .bind(abs_err)
    .bind(dir_correct)
    .bind(brier)
    .bind(score)
    .bind(now)
    .fetch_one(&state.db)
    .await
    {
        Ok(row) => (StatusCode::OK, Json(row)).into_response(),
        Err(e) => (
            StatusCode::UNPROCESSABLE_ENTITY,
            Json(serde_json::json!({ "detail": format!("Failed to score forecast: {e}") })),
        )
            .into_response(),
    }
}

#[allow(dead_code)]
fn _unused_naive_date(_d: NaiveDate) {}
