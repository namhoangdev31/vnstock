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
pub struct ScreenerQuery {
    pub min_pe: Option<f64>,
    pub max_pe: Option<f64>,
    pub min_pb: Option<f64>,
    pub max_pb: Option<f64>,
    pub min_roe: Option<f64>,
    pub max_roe: Option<f64>,
    pub min_roa: Option<f64>,
    pub max_debt_to_equity: Option<f64>,
    pub exchange: Option<String>,
    pub industry: Option<String>,
    pub limit: Option<i64>,
    pub skip: Option<i64>,
    pub cursor_roe: Option<f64>,
    pub cursor_instrument_id: Option<Uuid>,
}

#[derive(Debug, Deserialize)]
pub struct FinancialsQuery {
    pub report_type: Option<String>,
    pub period: Option<String>,
}

#[derive(Debug, Deserialize)]
pub struct RatiosQuery {
    pub period: Option<String>,
}

#[derive(Debug, Deserialize)]
pub struct RevisionsQuery {
    pub report_type: Option<String>,
    pub report_scope: Option<String>,
    pub period: Option<String>,
    pub year: i32,
    pub quarter: Option<i32>,
}

#[derive(Debug, Deserialize)]
pub struct AsOfQuery {
    pub as_of: DateTime<Utc>,
    pub report_type: Option<String>,
    pub report_scope: Option<String>,
    pub period: Option<String>,
    pub year: i32,
    pub quarter: Option<i32>,
}

#[derive(Debug, Serialize, sqlx::FromRow)]
pub struct ScreenerItemRow {
    pub instrument_id: Option<Uuid>,
    pub symbol: String,
    pub exchange: String,
    pub industry: Option<String>,
    pub pe: Option<f64>,
    pub pb: Option<f64>,
    pub roe: Option<f64>,
    pub roa: Option<f64>,
    pub debt_to_equity: Option<f64>,
    pub close_price: Option<f64>,
}

#[derive(Debug, Serialize, sqlx::FromRow)]
pub struct CompanyProfileRow {
    pub id: Uuid,
    pub symbol: String,
    pub company_name: Option<String>,
    pub short_name: Option<String>,
    pub exchange: Option<String>,
    pub industry: Option<String>,
    pub website: Option<String>,
    pub established_year: Option<i32>,
    pub no_employees: Option<i32>,
    pub charter_capital: Option<f64>,
    pub issue_share: Option<f64>,
    pub overview: Option<String>,
}

#[derive(Debug, Serialize, sqlx::FromRow)]
pub struct FinancialReportRow {
    pub report_type: String,
    pub report_scope: String,
    pub period: String,
    pub year: i32,
    pub quarter: Option<i32>,
    pub is_audited: bool,
    pub revenue: Option<f64>,
    pub gross_profit: Option<f64>,
    pub operating_profit: Option<f64>,
    pub net_profit_parent: Option<f64>,
    pub total_assets: Option<f64>,
    pub short_term_assets: Option<f64>,
    pub cash_and_equivalents: Option<f64>,
    pub total_liabilities: Option<f64>,
    pub short_term_debt: Option<f64>,
    pub long_term_debt: Option<f64>,
    pub owners_equity: Option<f64>,
    pub operating_cash_flow: Option<f64>,
    pub investing_cash_flow: Option<f64>,
    pub financing_cash_flow: Option<f64>,
    pub data: serde_json::Value,
}

#[derive(Debug, Serialize, sqlx::FromRow)]
pub struct FinancialRatioRow {
    pub period: String,
    pub year: i32,
    pub quarter: Option<i32>,
    pub pe: Option<f64>,
    pub pb: Option<f64>,
    pub roe: Option<f64>,
    pub roa: Option<f64>,
    pub eps: Option<f64>,
    pub bvps: Option<f64>,
    pub debt_to_equity: Option<f64>,
    pub ev_to_ebitda: Option<f64>,
    pub data: serde_json::Value,
}

#[derive(Debug, Serialize, sqlx::FromRow)]
pub struct RevisionRow {
    pub id: Uuid,
    pub report_id: Uuid,
    pub revision_number: i32,
    pub payload_hash: String,
    pub published_at: DateTime<Utc>,
    pub is_provisional: bool,
    pub restated_reason: Option<String>,
    pub data: serde_json::Value,
    pub created_at: DateTime<Utc>,
}

pub async fn screen_stocks(
    State(state): State<AppState>,
    CurrentUser(_user): CurrentUser,
    Query(q): Query<ScreenerQuery>,
) -> impl IntoResponse {
    let limit = q.limit.unwrap_or(50).clamp(1, 1000);
    let skip = q.skip.unwrap_or(0).max(0);
    let ex = q.exchange.as_deref().map(|s| s.trim().to_uppercase());

    let rows = sqlx::query_as::<_, ScreenerItemRow>(
        r#"SELECT instrument_id, symbol, exchange, industry, pe, pb, roe, roa,
                  debt_to_equity, close_price
           FROM screener_snapshot
           WHERE ($1::float8 IS NULL OR pe >= $1)
             AND ($2::float8 IS NULL OR pe <= $2)
             AND ($3::float8 IS NULL OR pb >= $3)
             AND ($4::float8 IS NULL OR pb <= $4)
             AND ($5::float8 IS NULL OR roe >= $5)
             AND ($6::float8 IS NULL OR roe <= $6)
             AND ($7::float8 IS NULL OR roa >= $7)
             AND ($8::float8 IS NULL OR debt_to_equity <= $8)
             AND ($9::text IS NULL OR exchange = $9)
             AND ($10::text IS NULL OR industry = $10)
             AND ($11::uuid IS NULL OR (COALESCE(roe, -1e9), instrument_id) < (COALESCE($12::float8, -1e9), $11))
           ORDER BY roe DESC NULLS LAST, instrument_id DESC
           OFFSET $13 LIMIT $14"#,
    )
    .bind(q.min_pe)
    .bind(q.max_pe)
    .bind(q.min_pb)
    .bind(q.max_pb)
    .bind(q.min_roe)
    .bind(q.max_roe)
    .bind(q.min_roa)
    .bind(q.max_debt_to_equity)
    .bind(&ex)
    .bind(&q.industry)
    .bind(q.cursor_instrument_id)
    .bind(q.cursor_roe)
    .bind(if q.cursor_instrument_id.is_some() { 0 } else { skip })
    .bind(limit)
    .fetch_all(&state.db)
    .await
    .unwrap_or_default();

    let count = rows.len();
    let next_cursor = rows.last().and_then(|r| {
        r.instrument_id.map(|id| {
            serde_json::json!({
                "roe": r.roe,
                "instrument_id": id,
            })
        })
    });

    (
        StatusCode::OK,
        Json(serde_json::json!({
            "count": count,
            "data": rows,
            "next_cursor": next_cursor,
        })),
    )
        .into_response()
}

pub async fn get_company_overview(
    State(state): State<AppState>,
    CurrentUser(_user): CurrentUser,
    Path(symbol): Path<String>,
) -> impl IntoResponse {
    let sym = symbol.trim().to_uppercase();
    match sqlx::query_as::<_, CompanyProfileRow>(
        r#"SELECT id, symbol, company_name, short_name, exchange, industry, website,
                  established_year, no_employees, charter_capital, issue_share, overview
           FROM company_profile WHERE symbol = $1"#,
    )
    .bind(&sym)
    .fetch_optional(&state.db)
    .await
    {
        Ok(Some(p)) => (StatusCode::OK, Json(p)).into_response(),
        Ok(None) => (
            StatusCode::NOT_FOUND,
            Json(serde_json::json!({ "detail": format!("Company profile not found for {sym}") })),
        )
            .into_response(),
        Err(e) => (
            StatusCode::INTERNAL_SERVER_ERROR,
            Json(serde_json::json!({ "detail": format!("Database error: {e}") })),
        )
            .into_response(),
    }
}

pub async fn get_financials(
    State(state): State<AppState>,
    CurrentUser(_user): CurrentUser,
    Path(symbol): Path<String>,
    Query(q): Query<FinancialsQuery>,
) -> impl IntoResponse {
    let sym = symbol.trim().to_uppercase();
    let rtype = q.report_type.unwrap_or_else(|| "income_statement".to_string());
    let period = q.period.unwrap_or_else(|| "quarterly".to_string());
    let rows = sqlx::query_as::<_, FinancialReportRow>(
        r#"SELECT report_type, report_scope, period, year, quarter, is_audited,
                  revenue, gross_profit, operating_profit, net_profit_parent,
                  total_assets, short_term_assets, cash_and_equivalents,
                  total_liabilities, short_term_debt, long_term_debt, owners_equity,
                  operating_cash_flow, investing_cash_flow, financing_cash_flow, data
           FROM financial_report
           WHERE symbol = $1 AND report_type = $2 AND period = $3
           ORDER BY year DESC, quarter DESC NULLS LAST"#,
    )
    .bind(&sym)
    .bind(&rtype)
    .bind(&period)
    .fetch_all(&state.db)
    .await
    .unwrap_or_default();

    let count = rows.len();
    (
        StatusCode::OK,
        Json(serde_json::json!({ "symbol": sym, "count": count, "data": rows })),
    )
        .into_response()
}

pub async fn get_financial_ratios(
    State(state): State<AppState>,
    CurrentUser(_user): CurrentUser,
    Path(symbol): Path<String>,
    Query(q): Query<RatiosQuery>,
) -> impl IntoResponse {
    let sym = symbol.trim().to_uppercase();
    let period = q.period.unwrap_or_else(|| "quarter".to_string());
    let rows = sqlx::query_as::<_, FinancialRatioRow>(
        r#"SELECT period, year, quarter, pe, pb, roe, roa, eps, bvps, debt_to_equity, ev_to_ebitda, data
           FROM financial_ratio
           WHERE symbol = $1 AND period = $2
           ORDER BY year DESC, quarter DESC NULLS LAST"#,
    )
    .bind(&sym)
    .bind(&period)
    .fetch_all(&state.db)
    .await
    .unwrap_or_default();

    let count = rows.len();
    (
        StatusCode::OK,
        Json(serde_json::json!({ "symbol": sym, "count": count, "data": rows })),
    )
        .into_response()
}

pub async fn get_shareholders(
    State(state): State<AppState>,
    CurrentUser(_user): CurrentUser,
    Path(symbol): Path<String>,
) -> impl IntoResponse {
    #[derive(Serialize, sqlx::FromRow)]
    struct Row {
        shareholder_name: String,
        share_own_percent: Option<f64>,
        quantity: Option<i64>,
        update_date: Option<NaiveDate>,
    }
    let sym = symbol.trim().to_uppercase();
    let rows = sqlx::query_as::<_, Row>(
        r#"SELECT shareholder_name, share_own_percent, quantity, update_date
           FROM company_shareholder WHERE symbol = $1 ORDER BY share_own_percent DESC NULLS LAST"#,
    )
    .bind(&sym)
    .fetch_all(&state.db)
    .await
    .unwrap_or_default();
    let count = rows.len();
    (StatusCode::OK, Json(serde_json::json!({ "symbol": sym, "count": count, "data": rows }))).into_response()
}

pub async fn get_officers(
    State(state): State<AppState>,
    CurrentUser(_user): CurrentUser,
    Path(symbol): Path<String>,
) -> impl IntoResponse {
    #[derive(Serialize, sqlx::FromRow)]
    struct Row {
        officer_name: String,
        officer_position: Option<String>,
        position_short_name: Option<String>,
        officer_own_percent: Option<f64>,
    }
    let sym = symbol.trim().to_uppercase();
    let rows = sqlx::query_as::<_, Row>(
        r#"SELECT officer_name, officer_position, position_short_name, officer_own_percent
           FROM company_officer WHERE symbol = $1 ORDER BY officer_own_percent DESC NULLS LAST"#,
    )
    .bind(&sym)
    .fetch_all(&state.db)
    .await
    .unwrap_or_default();
    let count = rows.len();
    (StatusCode::OK, Json(serde_json::json!({ "symbol": sym, "count": count, "data": rows }))).into_response()
}

pub async fn get_financial_report_revisions(
    State(state): State<AppState>,
    CurrentUser(_user): CurrentUser,
    Path(symbol): Path<String>,
    Query(q): Query<RevisionsQuery>,
) -> impl IntoResponse {
    let sym = symbol.trim().to_uppercase();
    let rtype = q.report_type.unwrap_or_else(|| "income_statement".to_string());
    let scope = q.report_scope.unwrap_or_else(|| "consolidated".to_string());
    let period = q.period.unwrap_or_else(|| "quarter".to_string());

    let report_id = sqlx::query_scalar::<_, Uuid>(
        r#"SELECT id FROM financial_report
           WHERE symbol = $1 AND report_type = $2 AND report_scope = $3
             AND period = $4 AND year = $5 AND ($6::int4 IS NULL OR quarter = $6)"#,
    )
    .bind(&sym)
    .bind(&rtype)
    .bind(&scope)
    .bind(&period)
    .bind(q.year)
    .bind(q.quarter)
    .fetch_optional(&state.db)
    .await
    .ok()
    .flatten();

    let Some(rid) = report_id else {
        return (
            StatusCode::NOT_FOUND,
            Json(serde_json::json!({
                "detail": format!("Financial report not found for {sym} {period} {} Q{}", q.year, q.quarter.unwrap_or(0))
            })),
        )
            .into_response();
    };

    let revisions = sqlx::query_as::<_, RevisionRow>(
        r#"SELECT id, report_id, revision_number, payload_hash, published_at,
                  is_provisional, restated_reason, data, created_at
           FROM financial_report_revision WHERE report_id = $1 ORDER BY revision_number DESC"#,
    )
    .bind(rid)
    .fetch_all(&state.db)
    .await
    .unwrap_or_default();

    let count = revisions.len();
    (
        StatusCode::OK,
        Json(serde_json::json!({
            "symbol": sym,
            "report_id": rid,
            "count": count,
            "revisions": revisions,
        })),
    )
        .into_response()
}

pub async fn get_point_in_time_financial_report(
    State(state): State<AppState>,
    CurrentUser(_user): CurrentUser,
    Path(symbol): Path<String>,
    Query(q): Query<AsOfQuery>,
) -> impl IntoResponse {
    let sym = symbol.trim().to_uppercase();
    let rtype = q.report_type.unwrap_or_else(|| "income_statement".to_string());
    let scope = q.report_scope.unwrap_or_else(|| "consolidated".to_string());
    let period = q.period.unwrap_or_else(|| "quarter".to_string());

    let rev = sqlx::query_as::<_, RevisionRow>(
        r#"SELECT r.id, r.report_id, r.revision_number, r.payload_hash, r.published_at,
                  r.is_provisional, r.restated_reason, r.data, r.created_at
           FROM financial_report_revision r
           INNER JOIN financial_report f ON r.report_id = f.id
           WHERE f.symbol = $1 AND f.report_type = $2 AND f.report_scope = $3
             AND f.period = $4 AND f.year = $5 AND ($6::int4 IS NULL OR f.quarter = $6)
             AND r.published_at <= $7
           ORDER BY r.revision_number DESC
           LIMIT 1"#,
    )
    .bind(&sym)
    .bind(&rtype)
    .bind(&scope)
    .bind(&period)
    .bind(q.year)
    .bind(q.quarter)
    .bind(q.as_of)
    .fetch_optional(&state.db)
    .await
    .ok()
    .flatten();

    match rev {
        Some(r) => (StatusCode::OK, Json(r)).into_response(),
        None => (
            StatusCode::NOT_FOUND,
            Json(serde_json::json!({ "detail": format!("No point-in-time revision found for {sym}") })),
        )
            .into_response(),
    }
}
