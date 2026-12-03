use axum::{
    extract::{Path, Query, State},
    http::StatusCode,
    response::IntoResponse,
    Json,
};
use serde::Deserialize;
use serde_json::{json, Value};
use sqlx::Row;

use crate::{auth::CurrentUser, market_client, AppState};

#[derive(Debug, Deserialize)]
pub struct VnstockSymbolsQuery {
    pub exchange: Option<String>,
}

#[derive(Debug, Deserialize)]
pub struct CapabilitiesQuery {
    pub status: Option<String>,
    pub module: Option<String>,
}

fn capabilities_catalog() -> Vec<(&'static str, Value)> {
    vec![
        (
            "quote.history",
            json!({
                "key": "quote.history",
                "module": "Quote",
                "status": "available",
                "description": "Historical OHLCV bars (1D/1m/5m/15m/1H/1W)",
                "sources": ["VCI", "TCBS", "KBS"]
            }),
        ),
        (
            "quote.intraday",
            json!({
                "key": "quote.intraday",
                "module": "Quote",
                "status": "available",
                "description": "Intraday tick-by-tick order matching flow",
                "sources": ["VCI", "TCBS"]
            }),
        ),
        (
            "listing.all_symbols",
            json!({
                "key": "listing.all_symbols",
                "module": "Listing",
                "status": "available",
                "description": "All symbols across HOSE, HNX, UPCOM, DERIVATIVES",
                "sources": ["VCI", "TCBS"]
            }),
        ),
        (
            "company.overview",
            json!({
                "key": "company.overview",
                "module": "Company",
                "status": "available",
                "description": "Company profile, shareholders, officers",
                "sources": ["VCI", "TCBS"]
            }),
        ),
        (
            "finance.statements",
            json!({
                "key": "finance.statements",
                "module": "Finance",
                "status": "available",
                "description": "Income statement, balance sheet, cash flow, financial ratios",
                "sources": ["VCI", "TCBS"]
            }),
        ),
        (
            "retail.macro",
            json!({
                "key": "retail.macro",
                "module": "Retail",
                "status": "available",
                "description": "Gold prices and USD/VND exchange rates",
                "sources": ["MSN", "KBS"]
            }),
        ),
    ]
}

pub async fn get_vnstock_symbols(
    State(state): State<AppState>,
    CurrentUser(_user): CurrentUser,
    Query(q): Query<VnstockSymbolsQuery>,
) -> impl IntoResponse {
    let exchange_filter = q.exchange.map(|e| e.trim().to_uppercase());
    let rows = sqlx::query(
        r#"SELECT symbol, organ_name, exchange
           FROM stock_symbol
           WHERE is_active = true
             AND ($1::text IS NULL OR UPPER(exchange) = $1)
           ORDER BY symbol ASC"#,
    )
    .bind(exchange_filter)
    .fetch_all(&state.db)
    .await
    .unwrap_or_default();

    let out: Vec<Value> = rows
        .into_iter()
        .map(|r| {
            json!({
                "symbol": r.get::<String, _>("symbol"),
                "organ_name": r.get::<Option<String>, _>("organ_name"),
                "exchange": r.get::<String, _>("exchange"),
            })
        })
        .collect();

    (StatusCode::OK, Json(out)).into_response()
}

pub async fn get_vnstock_sources(CurrentUser(_user): CurrentUser) -> impl IntoResponse {
    (StatusCode::OK, Json(vec!["VCI", "TCBS", "KBS", "MSN"])).into_response()
}

pub async fn get_vnstock_capabilities(
    CurrentUser(_user): CurrentUser,
    Query(q): Query<CapabilitiesQuery>,
) -> impl IntoResponse {
    let mut map = serde_json::Map::new();
    for (k, v) in capabilities_catalog() {
        if let Some(ref st) = q.status
            && v.get("status").and_then(|s| s.as_str()) != Some(st.as_str())
        {
            continue;
        }
        if let Some(ref m) = q.module
            && !v
                .get("module")
                .and_then(|s| s.as_str())
                .map(|s| s.eq_ignore_ascii_case(m))
                .unwrap_or(false)
        {
            continue;
        }
        map.insert(k.to_string(), v);
    }
    (StatusCode::OK, Json(Value::Object(map))).into_response()
}

#[derive(Debug, Deserialize)]
pub struct LiveQuoteQuery {
    pub start: String,
    pub end: String,
    pub interval: Option<String>,
}

pub async fn get_python_bridge_status(CurrentUser(_user): CurrentUser) -> impl IntoResponse {
    (StatusCode::OK, Json(market_client::runtime_status())).into_response()
}

pub async fn get_vnstock_live_symbols(
    State(state): State<AppState>,
    CurrentUser(_user): CurrentUser,
    Query(q): Query<VnstockSymbolsQuery>,
) -> impl IntoResponse {
    match market_client::fetch_vnstock_symbols(&state.http, q.exchange).await {
        Ok(val) => (StatusCode::OK, Json(val)).into_response(),
        Err(e) => (
            StatusCode::BAD_GATEWAY,
            Json(json!({ "detail": e })),
        )
            .into_response(),
    }
}

pub async fn get_vnstock_live_quote(
    State(state): State<AppState>,
    CurrentUser(_user): CurrentUser,
    Path(symbol): Path<String>,
    Query(q): Query<LiveQuoteQuery>,
) -> impl IntoResponse {
    let interval = q.interval.unwrap_or_else(|| "1D".to_string());
    match market_client::fetch_vnstock_quote_history(&state.http, symbol, q.start, q.end, interval)
        .await
    {
        Ok(val) => (StatusCode::OK, Json(val)).into_response(),
        Err(e) => (
            StatusCode::BAD_GATEWAY,
            Json(json!({ "detail": e })),
        )
            .into_response(),
    }
}

pub async fn get_vnstock_capability_detail(
    CurrentUser(_user): CurrentUser,
    Path(key): Path<String>,
) -> impl IntoResponse {
    for (k, v) in capabilities_catalog() {
        if k == key {
            return (StatusCode::OK, Json(v)).into_response();
        }
    }
    (
        StatusCode::NOT_FOUND,
        Json(json!({ "detail": format!("Capability '{key}' không tồn tại trong VnstockCapabilityRegistry") })),
    )
        .into_response()
}
