use axum::{
    extract::{Path, Query, State},
    http::StatusCode,
    response::IntoResponse,
    Json,
};
use chrono::{DateTime, NaiveDate, Utc};
use serde::{Deserialize, Serialize};
use uuid::Uuid;

use crate::{auth::CurrentUser, AppState};

#[derive(Debug, Deserialize)]
pub struct SymbolsQuery {
    pub skip: Option<i64>,
    pub limit: Option<i64>,
    pub exchange: Option<String>,
    pub asset_type: Option<String>,
    pub search: Option<String>,
}

#[derive(Debug, Deserialize)]
pub struct DailyPriceQuery {
    pub start: NaiveDate,
    pub end: Option<NaiveDate>,
}

#[derive(Debug, Deserialize)]
pub struct WarrantsQuery {
    pub underlying_symbol: Option<String>,
    pub skip: Option<i64>,
    pub limit: Option<i64>,
}

#[derive(Debug, Deserialize)]
pub struct BondsQuery {
    pub bond_type: Option<String>,
    pub issuer_symbol: Option<String>,
    pub skip: Option<i64>,
    pub limit: Option<i64>,
}

#[derive(Debug, Deserialize)]
pub struct SyncLogsQuery {
    pub limit: Option<i64>,
}

#[derive(Debug, Serialize, sqlx::FromRow)]
pub struct StockSymbolRow {
    pub id: Uuid,
    pub symbol: String,
    pub organ_name: Option<String>,
    pub organ_short_name: Option<String>,
    pub exchange: String,
    pub asset_type: String,
    pub icb_name2: Option<String>,
    pub is_active: bool,
    pub created_at: DateTime<Utc>,
    pub updated_at: DateTime<Utc>,
}

#[derive(Debug, Serialize, sqlx::FromRow)]
pub struct DailyBarRow {
    pub id: Uuid,
    pub symbol: String,
    pub trading_date: NaiveDate,
    pub open: f64,
    pub high: f64,
    pub low: f64,
    pub close: f64,
    pub volume: i64,
    pub value: Option<f64>,
    pub source: String,
}

#[derive(Debug, Serialize, sqlx::FromRow)]
pub struct WarrantRow {
    pub id: Uuid,
    pub symbol: String,
    pub underlying_symbol: String,
    pub issuer: Option<String>,
    pub exercise_price: Option<f64>,
    pub exercise_ratio: Option<String>,
    pub maturity_date: Option<NaiveDate>,
    pub warrant_type: Option<String>,
}

#[derive(Debug, Serialize, sqlx::FromRow)]
pub struct BondRow {
    pub id: Uuid,
    pub symbol: String,
    pub issuer_symbol: Option<String>,
    pub bond_type: Option<String>,
    pub coupon_rate: Option<f64>,
    pub maturity_date: Option<NaiveDate>,
    pub par_value: Option<f64>,
}

#[derive(Debug, Serialize, sqlx::FromRow)]
pub struct SyncLogRow {
    pub id: Uuid,
    pub sync_type: String,
    pub symbol: Option<String>,
    pub status: String,
    pub records_processed: i64,
    pub error_message: Option<String>,
    pub started_at: DateTime<Utc>,
    pub finished_at: Option<DateTime<Utc>>,
}

pub async fn list_symbols(
    State(state): State<AppState>,
    CurrentUser(_user): CurrentUser,
    Query(q): Query<SymbolsQuery>,
) -> impl IntoResponse {
    let skip = q.skip.unwrap_or(0).max(0);
    let limit = q.limit.unwrap_or(100).clamp(1, 1000);
    let ex = q.exchange.as_deref().map(|s| s.trim().to_uppercase());
    let search_pat = q.search.as_ref().map(|s| format!("%{}%", s.trim().to_uppercase()));

    let count = sqlx::query_scalar::<_, i64>(
        r#"SELECT COUNT(*) FROM stock_symbol
           WHERE ($1::text IS NULL OR exchange::text = $1)
             AND ($2::text IS NULL OR asset_type = $2)
             AND ($3::text IS NULL OR UPPER(symbol) LIKE $3 OR UPPER(COALESCE(organ_name, '')) LIKE $3)"#,
    )
    .bind(&ex)
    .bind(&q.asset_type)
    .bind(&search_pat)
    .fetch_one(&state.db)
    .await;

    let rows = sqlx::query_as::<_, StockSymbolRow>(
        r#"SELECT id, symbol, organ_name, organ_short_name, exchange::text, asset_type,
                  icb_name2, is_active, created_at, updated_at
           FROM stock_symbol
           WHERE ($1::text IS NULL OR exchange::text = $1)
             AND ($2::text IS NULL OR asset_type = $2)
             AND ($3::text IS NULL OR UPPER(symbol) LIKE $3 OR UPPER(COALESCE(organ_name, '')) LIKE $3)
           ORDER BY symbol ASC
           OFFSET $4 LIMIT $5"#,
    )
    .bind(&ex)
    .bind(&q.asset_type)
    .bind(&search_pat)
    .bind(skip)
    .bind(limit)
    .fetch_all(&state.db)
    .await;

    match (count, rows) {
        (Ok(c), Ok(data)) => (
            StatusCode::OK,
            Json(serde_json::json!({ "data": data, "count": c })),
        )
            .into_response(),
        (Err(e), _) | (_, Err(e)) => (
            StatusCode::INTERNAL_SERVER_ERROR,
            Json(serde_json::json!({ "detail": format!("Database error: {e}") })),
        )
            .into_response(),
    }
}

pub async fn get_symbol_by_id(
    State(state): State<AppState>,
    CurrentUser(_user): CurrentUser,
    Path(symbol_id): Path<Uuid>,
) -> impl IntoResponse {
    match sqlx::query_as::<_, StockSymbolRow>(
        r#"SELECT id, symbol, organ_name, organ_short_name, exchange::text, asset_type,
                  icb_name2, is_active, created_at, updated_at
           FROM stock_symbol WHERE id = $1"#,
    )
    .bind(symbol_id)
    .fetch_optional(&state.db)
    .await
    {
        Ok(Some(row)) => (StatusCode::OK, Json(row)).into_response(),
        Ok(None) => (
            StatusCode::NOT_FOUND,
            Json(serde_json::json!({ "detail": format!("Stock symbol not found for ID: {symbol_id}") })),
        )
            .into_response(),
        Err(e) => (
            StatusCode::INTERNAL_SERVER_ERROR,
            Json(serde_json::json!({ "detail": format!("Database error: {e}") })),
        )
            .into_response(),
    }
}

pub async fn get_index_constituents(
    State(state): State<AppState>,
    CurrentUser(_user): CurrentUser,
    Path(group): Path<String>,
) -> impl IntoResponse {
    #[derive(Serialize, sqlx::FromRow)]
    struct ConstituentRow {
        index_code: String,
        symbol: String,
        weight: Option<f64>,
    }
    let grp = group.trim().to_uppercase();
    let rows = sqlx::query_as::<_, ConstituentRow>(
        r#"SELECT index_code, symbol, weight FROM index_constituent
           WHERE index_code = $1 ORDER BY weight DESC NULLS LAST, symbol ASC"#,
    )
    .bind(&grp)
    .fetch_all(&state.db)
    .await
    .unwrap_or_default();

    let count = rows.len();
    (
        StatusCode::OK,
        Json(serde_json::json!({
            "index_code": grp,
            "count": count,
            "constituents": rows,
        })),
    )
        .into_response()
}

pub async fn get_daily_price(
    State(state): State<AppState>,
    CurrentUser(_user): CurrentUser,
    Path(symbol): Path<String>,
    Query(q): Query<DailyPriceQuery>,
) -> impl IntoResponse {
    let sym = symbol.trim().to_uppercase();
    let end = q.end.unwrap_or_else(|| Utc::now().date_naive());
    let rows = sqlx::query_as::<_, DailyBarRow>(
        r#"SELECT id, symbol, trading_date, open, high, low, close, volume, value, source
           FROM stock_ohlcv_daily
           WHERE symbol = $1 AND trading_date >= $2 AND trading_date <= $3
           ORDER BY trading_date ASC"#,
    )
    .bind(&sym)
    .bind(q.start)
    .bind(end)
    .fetch_all(&state.db)
    .await;

    match rows {
        Ok(data) => {
            let count = data.len();
            (
                StatusCode::OK,
                Json(serde_json::json!({
                    "symbol": sym,
                    "start": q.start,
                    "end": end,
                    "count": count,
                    "data": data,
                })),
            )
                .into_response()
        }
        Err(e) => (
            StatusCode::INTERNAL_SERVER_ERROR,
            Json(serde_json::json!({ "detail": format!("Database error: {e}") })),
        )
            .into_response(),
    }
}

pub async fn get_related_assets(
    State(state): State<AppState>,
    CurrentUser(_user): CurrentUser,
    Path(symbol): Path<String>,
) -> impl IntoResponse {
    let sym = symbol.trim().to_uppercase();
    let base = sqlx::query_as::<_, StockSymbolRow>(
        r#"SELECT id, symbol, organ_name, organ_short_name, exchange::text, asset_type,
                  icb_name2, is_active, created_at, updated_at
           FROM stock_symbol WHERE symbol = $1"#,
    )
    .bind(&sym)
    .fetch_optional(&state.db)
    .await;

    let base_row = match base {
        Ok(Some(r)) => r,
        Ok(None) => {
            return (
                StatusCode::NOT_FOUND,
                Json(serde_json::json!({ "detail": format!("Không tìm thấy mã chứng khoán: {sym}") })),
            )
                .into_response();
        }
        Err(e) => {
            return (
                StatusCode::INTERNAL_SERVER_ERROR,
                Json(serde_json::json!({ "detail": format!("Database error: {e}") })),
            )
                .into_response();
        }
    };

    let warrants = sqlx::query_as::<_, WarrantRow>(
        r#"SELECT id, symbol, underlying_symbol, issuer, exercise_price, exercise_ratio,
                  maturity_date, warrant_type
           FROM covered_warrant WHERE underlying_symbol = $1 ORDER BY symbol ASC"#,
    )
    .bind(&sym)
    .fetch_all(&state.db)
    .await
    .unwrap_or_default();

    let bonds = sqlx::query_as::<_, BondRow>(
        r#"SELECT id, symbol, issuer_symbol, bond_type, coupon_rate, maturity_date, par_value
           FROM bond_specification WHERE issuer_symbol = $1 ORDER BY symbol ASC"#,
    )
    .bind(&sym)
    .fetch_all(&state.db)
    .await
    .unwrap_or_default();

    (
        StatusCode::OK,
        Json(serde_json::json!({
            "symbol": base_row.symbol,
            "stock": base_row,
            "warrants": warrants,
            "bonds": bonds,
            "derivatives": [],
            "indices": [],
        })),
    )
        .into_response()
}

pub async fn list_covered_warrants(
    State(state): State<AppState>,
    CurrentUser(_user): CurrentUser,
    Query(q): Query<WarrantsQuery>,
) -> impl IntoResponse {
    let skip = q.skip.unwrap_or(0).max(0);
    let limit = q.limit.unwrap_or(100).clamp(1, 1000);
    let underlying = q.underlying_symbol.as_deref().map(|s| s.trim().to_uppercase());
    let rows = sqlx::query_as::<_, WarrantRow>(
        r#"SELECT id, symbol, underlying_symbol, issuer, exercise_price, exercise_ratio,
                  maturity_date, warrant_type
           FROM covered_warrant
           WHERE ($1::text IS NULL OR underlying_symbol = $1)
           ORDER BY symbol ASC OFFSET $2 LIMIT $3"#,
    )
    .bind(&underlying)
    .bind(skip)
    .bind(limit)
    .fetch_all(&state.db)
    .await
    .unwrap_or_default();
    (StatusCode::OK, Json(rows)).into_response()
}

pub async fn list_bonds(
    State(state): State<AppState>,
    CurrentUser(_user): CurrentUser,
    Query(q): Query<BondsQuery>,
) -> impl IntoResponse {
    let skip = q.skip.unwrap_or(0).max(0);
    let limit = q.limit.unwrap_or(100).clamp(1, 1000);
    let issuer = q.issuer_symbol.as_deref().map(|s| s.trim().to_uppercase());
    let rows = sqlx::query_as::<_, BondRow>(
        r#"SELECT id, symbol, issuer_symbol, bond_type, coupon_rate, maturity_date, par_value
           FROM bond_specification
           WHERE ($1::text IS NULL OR bond_type = $1)
             AND ($2::text IS NULL OR issuer_symbol = $2)
           ORDER BY symbol ASC OFFSET $3 LIMIT $4"#,
    )
    .bind(&q.bond_type)
    .bind(&issuer)
    .bind(skip)
    .bind(limit)
    .fetch_all(&state.db)
    .await
    .unwrap_or_default();
    (StatusCode::OK, Json(rows)).into_response()
}

pub async fn list_sync_logs(
    State(state): State<AppState>,
    CurrentUser(_user): CurrentUser,
    Query(q): Query<SyncLogsQuery>,
) -> impl IntoResponse {
    let limit = q.limit.unwrap_or(50).clamp(1, 500);
    let rows = sqlx::query_as::<_, SyncLogRow>(
        r#"SELECT id, sync_type, symbol, status, records_processed, error_message, started_at, finished_at
           FROM data_sync_log ORDER BY started_at DESC LIMIT $1"#,
    )
    .bind(limit)
    .fetch_all(&state.db)
    .await
    .unwrap_or_default();
    (StatusCode::OK, Json(rows)).into_response()
}
