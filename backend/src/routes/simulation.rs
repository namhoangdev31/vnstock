use axum::{
    extract::{Path, Query, State},
    http::StatusCode,
    response::IntoResponse,
    Json,
};
use chrono::{DateTime, Utc};
use serde::{Deserialize, Serialize};
use uuid::Uuid;

use crate::{auth::CurrentUser, domain::settlement::SettlementService, AppState};
use chrono_tz::Asia::Ho_Chi_Minh;
use std::collections::HashMap;

const DEFAULT_INITIAL_BALANCE: f64 = 100_000_000.0;
const MAINTENANCE_MARGIN_RATE: f64 = 0.13;
const FORCE_LIQUIDATION_RATIO: f64 = 0.10;
const VN30F1M_MULTIPLIER: f64 = 100_000.0;
const EQUITY_FEE_RATE: f64 = 0.0015;
const EQUITY_TAX_RATE: f64 = 0.001;
const DERIVATIVE_FEE_RATE: f64 = 0.00025;
const DERIVATIVE_MARGIN_RATE: f64 = 0.135;

fn round_money(v: f64) -> f64 {
    if !v.is_finite() {
        return v;
    }
    v.round_ties_even()
}

fn round4(v: f64) -> f64 {
    if !v.is_finite() {
        return v;
    }
    (v * 10_000.0).round_ties_even() / 10_000.0
}

#[derive(Debug, Serialize, sqlx::FromRow)]
pub struct PortfolioRow {
    pub id: Uuid,
    pub user_id: Uuid,
    pub name: String,
    pub initial_balance: f64,
    pub cash_balance: f64,
    pub margin_used: f64,
    pub equity: f64,
    pub created_at: DateTime<Utc>,
    pub updated_at: DateTime<Utc>,
}

#[derive(Debug, Serialize, sqlx::FromRow)]
pub struct PositionRow {
    pub id: Uuid,
    pub portfolio_id: Uuid,
    pub symbol: String,
    pub side: String,
    pub quantity: i64,
    pub entry_price: f64,
    pub current_price: f64,
    pub unrealized_pnl: f64,
    pub realized_pnl: f64,
    pub margin_required: f64,
    pub status: String,
    pub settlement_date: Option<chrono::NaiveDate>,
    pub created_at: DateTime<Utc>,
    pub updated_at: DateTime<Utc>,
}

#[derive(Debug, Serialize, sqlx::FromRow)]
pub struct OrderRow {
    pub id: Uuid,
    pub portfolio_id: Uuid,
    pub symbol: String,
    pub side: String,
    pub order_type: String,
    pub quantity: i64,
    pub price: f64,
    pub stop_price: Option<f64>,
    pub filled_quantity: i64,
    pub filled_price: f64,
    pub fee: f64,
    pub tax: f64,
    pub status: String,
    pub reject_reason: Option<String>,
    pub source_signal_id: Option<String>,
    pub created_at: DateTime<Utc>,
    pub updated_at: DateTime<Utc>,
}

#[derive(Debug, Deserialize)]
pub struct PortfolioCreateRequest {
    #[serde(default = "default_portfolio_name")]
    pub name: String,
    #[serde(default = "default_balance")]
    pub initial_balance: f64,
}

fn default_portfolio_name() -> String {
    "Default Portfolio".to_string()
}

fn default_balance() -> f64 {
    DEFAULT_INITIAL_BALANCE
}

#[derive(Debug, Serialize, sqlx::FromRow)]
pub struct TradeRow {
    pub id: Uuid,
    pub portfolio_id: Uuid,
    pub order_id: Option<Uuid>,
    pub symbol: String,
    pub side: String,
    pub quantity: i64,
    pub price: f64,
    pub fee: f64,
    pub tax: f64,
    pub realized_pnl: f64,
    pub executed_at: DateTime<Utc>,
}

#[derive(Debug, Deserialize)]
pub struct OrdersQuery {
    pub portfolio_id: Option<Uuid>,
    pub limit: Option<i64>,
}

#[derive(Debug, Deserialize)]
pub struct MarkToMarketRequest {
    pub prices: HashMap<String, f64>,
}

#[derive(Debug, Deserialize)]
pub struct OrderCreateRequest {
    pub symbol: String,
    pub side: String,
    pub quantity: i64,
    pub price: f64,
    #[serde(default = "default_order_type")]
    pub order_type: String,
    pub stop_price: Option<f64>,
}

fn default_order_type() -> String {
    "MARKET".to_string()
}

#[derive(Debug, Deserialize)]
pub struct PositionCloseRequest {
    pub quantity: i64,
    pub price: f64,
}

fn is_derivative(symbol: &str) -> bool {
    let s = symbol.trim().to_uppercase();
    s.starts_with("VN30F") || s.starts_with("GB")
}

async fn fetch_owned_portfolio(
    db: &sqlx::PgPool,
    portfolio_id: Uuid,
    user_id: Uuid,
) -> Result<PortfolioRow, axum::response::Response> {
    let row = sqlx::query_as::<_, PortfolioRow>(
        r#"SELECT id, user_id, name, initial_balance, cash_balance, margin_used, equity, created_at, updated_at
           FROM simulation_portfolio WHERE id = $1 AND user_id = $2"#,
    )
    .bind(portfolio_id)
    .bind(user_id)
    .fetch_optional(db)
    .await
    .map_err(|e| {
        (
            StatusCode::INTERNAL_SERVER_ERROR,
            Json(serde_json::json!({ "detail": format!("Database error: {e}") })),
        )
            .into_response()
    })?;

    row.ok_or_else(|| {
        (
            StatusCode::NOT_FOUND,
            Json(serde_json::json!({ "detail": format!("Portfolio {portfolio_id} not found") })),
        )
            .into_response()
    })
}

pub async fn create_portfolio(
    State(state): State<AppState>,
    CurrentUser(user): CurrentUser,
    Json(body): Json<PortfolioCreateRequest>,
) -> impl IntoResponse {
    let id = Uuid::new_v4();
    let now = Utc::now();
    let res = sqlx::query_as::<_, PortfolioRow>(
        r#"INSERT INTO simulation_portfolio
           (id, user_id, name, initial_balance, cash_balance, margin_used, equity, created_at, updated_at)
           VALUES ($1, $2, $3, $4, $4, 0.0, $4, $5, $5)
           RETURNING id, user_id, name, initial_balance, cash_balance, margin_used, equity, created_at, updated_at"#,
    )
    .bind(id)
    .bind(user.id)
    .bind(&body.name)
    .bind(body.initial_balance)
    .bind(now)
    .fetch_one(&state.db)
    .await;

    match res {
        Ok(p) => (StatusCode::OK, Json(p)).into_response(),
        Err(e) => (
            StatusCode::INTERNAL_SERVER_ERROR,
            Json(serde_json::json!({ "detail": format!("Database error: {e}") })),
        )
            .into_response(),
    }
}

pub async fn list_portfolios(
    State(state): State<AppState>,
    CurrentUser(user): CurrentUser,
) -> impl IntoResponse {
    let res = sqlx::query_as::<_, PortfolioRow>(
        r#"SELECT id, user_id, name, initial_balance, cash_balance, margin_used, equity, created_at, updated_at
           FROM simulation_portfolio WHERE user_id = $1 ORDER BY created_at DESC"#,
    )
    .bind(user.id)
    .fetch_all(&state.db)
    .await;

    match res {
        Ok(rows) => {
            let count = rows.len();
            (
                StatusCode::OK,
                Json(serde_json::json!({ "data": rows, "count": count })),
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

pub async fn get_portfolio(
    State(state): State<AppState>,
    CurrentUser(user): CurrentUser,
    Path(portfolio_id): Path<Uuid>,
) -> impl IntoResponse {
    match fetch_owned_portfolio(&state.db, portfolio_id, user.id).await {
        Ok(p) => (StatusCode::OK, Json(p)).into_response(),
        Err(resp) => resp,
    }
}

pub async fn list_positions(
    State(state): State<AppState>,
    CurrentUser(user): CurrentUser,
    Path(portfolio_id): Path<Uuid>,
) -> impl IntoResponse {
    if let Err(resp) = fetch_owned_portfolio(&state.db, portfolio_id, user.id).await {
        return resp;
    }

    let res = sqlx::query_as::<_, PositionRow>(
        r#"SELECT id, portfolio_id, symbol, side, quantity, entry_price, current_price,
                  unrealized_pnl, realized_pnl, margin_required, status, settlement_date,
                  created_at, updated_at
           FROM simulation_position
           WHERE portfolio_id = $1 AND status = 'OPEN'
           ORDER BY created_at DESC"#,
    )
    .bind(portfolio_id)
    .fetch_all(&state.db)
    .await;

    match res {
        Ok(rows) => (StatusCode::OK, Json(rows)).into_response(),
        Err(e) => (
            StatusCode::INTERNAL_SERVER_ERROR,
            Json(serde_json::json!({ "detail": format!("Database error: {e}") })),
        )
            .into_response(),
    }
}

pub async fn list_orders(
    State(state): State<AppState>,
    CurrentUser(user): CurrentUser,
    Query(q): Query<OrdersQuery>,
) -> impl IntoResponse {
    let limit = q.limit.unwrap_or(100).clamp(1, 1000);
    let res = if let Some(pid) = q.portfolio_id {
        if let Err(resp) = fetch_owned_portfolio(&state.db, pid, user.id).await {
            return resp;
        }
        sqlx::query_as::<_, OrderRow>(
            r#"SELECT id, portfolio_id, symbol, side, order_type, quantity, price, stop_price,
                      filled_quantity, filled_price, fee, tax, status, reject_reason,
                      source_signal_id, created_at, updated_at
               FROM simulation_order
               WHERE portfolio_id = $1
               ORDER BY created_at DESC
               LIMIT $2"#,
        )
        .bind(pid)
        .bind(limit)
        .fetch_all(&state.db)
        .await
    } else {
        sqlx::query_as::<_, OrderRow>(
            r#"SELECT o.id, o.portfolio_id, o.symbol, o.side, o.order_type, o.quantity, o.price,
                      o.stop_price, o.filled_quantity, o.filled_price, o.fee, o.tax, o.status,
                      o.reject_reason, o.source_signal_id, o.created_at, o.updated_at
               FROM simulation_order o
               INNER JOIN simulation_portfolio p ON o.portfolio_id = p.id
               WHERE p.user_id = $1
               ORDER BY o.created_at DESC
               LIMIT $2"#,
        )
        .bind(user.id)
        .bind(limit)
        .fetch_all(&state.db)
        .await
    };

    match res {
        Ok(rows) => (StatusCode::OK, Json(rows)).into_response(),
        Err(e) => (
            StatusCode::INTERNAL_SERVER_ERROR,
            Json(serde_json::json!({ "detail": format!("Database error: {e}") })),
        )
            .into_response(),
    }
}

pub async fn get_margin_status(
    State(state): State<AppState>,
    CurrentUser(user): CurrentUser,
    Path(portfolio_id): Path<Uuid>,
) -> impl IntoResponse {
    let portfolio = match fetch_owned_portfolio(&state.db, portfolio_id, user.id).await {
        Ok(p) => p,
        Err(resp) => return resp,
    };

    let positions = match sqlx::query_as::<_, PositionRow>(
        r#"SELECT id, portfolio_id, symbol, side, quantity, entry_price, current_price,
                  unrealized_pnl, realized_pnl, margin_required, status, settlement_date,
                  created_at, updated_at
           FROM simulation_position
           WHERE portfolio_id = $1 AND status = 'OPEN'"#,
    )
    .bind(portfolio_id)
    .fetch_all(&state.db)
    .await
    {
        Ok(rows) => rows,
        Err(e) => {
            return (
                StatusCode::INTERNAL_SERVER_ERROR,
                Json(serde_json::json!({ "detail": format!("Database error: {e}") })),
            )
                .into_response();
        }
    };

    let total_position_value: f64 = positions
        .iter()
        .filter(|p| is_derivative(&p.symbol))
        .map(|p| (p.quantity as f64) * p.current_price * VN30F1M_MULTIPLIER)
        .sum();

    let margin_ratio = if total_position_value <= 0.0 {
        None
    } else {
        Some(portfolio.equity / total_position_value)
    };

    let status = match margin_ratio {
        None => "SAFE",
        Some(r) if r < FORCE_LIQUIDATION_RATIO => "FORCE_LIQUIDATION",
        Some(r) if r < MAINTENANCE_MARGIN_RATE => "CALL_MARGIN",
        Some(_) => "SAFE",
    };

    (
        StatusCode::OK,
        Json(serde_json::json!({
            "portfolio_id": portfolio.id,
            "equity": portfolio.equity,
            "margin_used": portfolio.margin_used,
            "total_position_value": total_position_value,
            "margin_ratio": margin_ratio,
            "status": status,
        })),
    )
        .into_response()
}

pub async fn mark_to_market(
    State(state): State<AppState>,
    CurrentUser(user): CurrentUser,
    Path(portfolio_id): Path<Uuid>,
    Json(body): Json<MarkToMarketRequest>,
) -> impl IntoResponse {
    let mut portfolio = match fetch_owned_portfolio(&state.db, portfolio_id, user.id).await {
        Ok(p) => p,
        Err(resp) => return resp,
    };

    let positions = match sqlx::query_as::<_, PositionRow>(
        r#"SELECT id, portfolio_id, symbol, side, quantity, entry_price, current_price,
                  unrealized_pnl, realized_pnl, margin_required, status, settlement_date,
                  created_at, updated_at
           FROM simulation_position
           WHERE portfolio_id = $1 AND status = 'OPEN'"#,
    )
    .bind(portfolio_id)
    .fetch_all(&state.db)
    .await
    {
        Ok(rows) => rows,
        Err(e) => {
            return (
                StatusCode::INTERNAL_SERVER_ERROR,
                Json(serde_json::json!({ "detail": format!("Database error: {e}") })),
            )
                .into_response();
        }
    };

    let now = Utc::now();
    let mut total_unrealized = 0.0;
    for pos in positions {
        let mult = if is_derivative(&pos.symbol) {
            VN30F1M_MULTIPLIER
        } else {
            1.0
        };
        let sign = if pos.side == "LONG" { 1.0 } else { -1.0 };
        if let Some(&new_price) = body.prices.get(&pos.symbol) {
            let new_unrealized =
                round_money((new_price - pos.entry_price) * (pos.quantity as f64) * mult * sign);
            let _ = sqlx::query(
                r#"UPDATE simulation_position SET current_price = $1, unrealized_pnl = $2, updated_at = $3 WHERE id = $4"#,
            )
            .bind(new_price)
            .bind(new_unrealized)
            .bind(now)
            .bind(pos.id)
            .execute(&state.db)
            .await;
            total_unrealized += new_unrealized;
        } else {
            total_unrealized += pos.unrealized_pnl;
        }
    }

    portfolio.equity = round_money(portfolio.cash_balance + portfolio.margin_used + total_unrealized);
    portfolio.updated_at = now;

    match sqlx::query_as::<_, PortfolioRow>(
        r#"UPDATE simulation_portfolio SET equity = $1, updated_at = $2 WHERE id = $3
           RETURNING id, user_id, name, initial_balance, cash_balance, margin_used, equity, created_at, updated_at"#,
    )
    .bind(portfolio.equity)
    .bind(now)
    .bind(portfolio.id)
    .fetch_one(&state.db)
    .await
    {
        Ok(p) => (StatusCode::OK, Json(p)).into_response(),
        Err(e) => (
            StatusCode::INTERNAL_SERVER_ERROR,
            Json(serde_json::json!({ "detail": format!("Database error: {e}") })),
        )
            .into_response(),
    }
}

pub async fn cancel_order(
    State(state): State<AppState>,
    CurrentUser(user): CurrentUser,
    Path(order_id): Path<Uuid>,
) -> impl IntoResponse {
    let order = match sqlx::query_as::<_, OrderRow>(
        r#"SELECT id, portfolio_id, symbol, side, order_type, quantity, price, stop_price,
                  filled_quantity, filled_price, fee, tax, status, reject_reason,
                  source_signal_id, created_at, updated_at
           FROM simulation_order WHERE id = $1"#,
    )
    .bind(order_id)
    .fetch_optional(&state.db)
    .await
    {
        Ok(Some(o)) => o,
        Ok(None) => {
            return (
                StatusCode::NOT_FOUND,
                Json(serde_json::json!({ "detail": "Order not found" })),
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

    if let Err(resp) = fetch_owned_portfolio(&state.db, order.portfolio_id, user.id).await {
        return resp;
    }

    if order.status != "PENDING" {
        return (
            StatusCode::UNPROCESSABLE_ENTITY,
            Json(serde_json::json!({ "detail": format!("Only PENDING orders can be cancelled (got {})", order.status) })),
        )
            .into_response();
    }

    let now = Utc::now();
    match sqlx::query_as::<_, OrderRow>(
        r#"UPDATE simulation_order SET status = 'CANCELLED', updated_at = $1 WHERE id = $2
           RETURNING id, portfolio_id, symbol, side, order_type, quantity, price, stop_price,
                     filled_quantity, filled_price, fee, tax, status, reject_reason,
                     source_signal_id, created_at, updated_at"#,
    )
    .bind(now)
    .bind(order_id)
    .fetch_one(&state.db)
    .await
    {
        Ok(o) => (StatusCode::OK, Json(o)).into_response(),
        Err(e) => (
            StatusCode::INTERNAL_SERVER_ERROR,
            Json(serde_json::json!({ "detail": format!("Database error: {e}") })),
        )
            .into_response(),
    }
}

pub async fn place_order(
    State(state): State<AppState>,
    CurrentUser(user): CurrentUser,
    Path(portfolio_id): Path<Uuid>,
    Json(body): Json<OrderCreateRequest>,
) -> impl IntoResponse {
    let mut portfolio = match fetch_owned_portfolio(&state.db, portfolio_id, user.id).await {
        Ok(p) => p,
        Err(resp) => return resp,
    };

    let side_norm = body.side.trim().to_uppercase();
    if !matches!(side_norm.as_str(), "BUY" | "SELL" | "LONG" | "SHORT") {
        return (
            StatusCode::UNPROCESSABLE_ENTITY,
            Json(serde_json::json!({ "detail": format!("Invalid order side: {}", body.side) })),
        )
            .into_response();
    }
    if body.quantity <= 0 {
        return (
            StatusCode::UNPROCESSABLE_ENTITY,
            Json(serde_json::json!({ "detail": "quantity must be positive" })),
        )
            .into_response();
    }
    if body.price <= 0.0 {
        return (
            StatusCode::UNPROCESSABLE_ENTITY,
            Json(serde_json::json!({ "detail": "price must be positive" })),
        )
            .into_response();
    }
    let deriv = is_derivative(&body.symbol);
    if !deriv && matches!(side_norm.as_str(), "SHORT" | "LONG") {
        return (
            StatusCode::UNPROCESSABLE_ENTITY,
            Json(serde_json::json!({ "detail": format!("{side_norm} orders are only valid for derivatives, not equities") })),
        )
            .into_response();
    }
    let order_type = body.order_type.trim().to_uppercase();
    if order_type == "STOP" && body.stop_price.is_none() {
        return (
            StatusCode::UNPROCESSABLE_ENTITY,
            Json(serde_json::json!({ "detail": "STOP orders require a stop_price" })),
        )
            .into_response();
    }

    let is_bullish = matches!(side_norm.as_str(), "BUY" | "LONG");
    let target_side = if is_bullish { "LONG" } else { "SHORT" };
    let opp_side = if is_bullish { "SHORT" } else { "LONG" };

    let opp_pos = sqlx::query_as::<_, PositionRow>(
        r#"SELECT id, portfolio_id, symbol, side, quantity, entry_price, current_price,
                  unrealized_pnl, realized_pnl, margin_required, status, settlement_date,
                  created_at, updated_at
           FROM simulation_position
           WHERE portfolio_id = $1 AND symbol = $2 AND side = $3 AND status = 'OPEN'"#,
    )
    .bind(portfolio.id)
    .bind(&body.symbol)
    .bind(opp_side)
    .fetch_optional(&state.db)
    .await
    .unwrap_or(None);

    let same_pos = if opp_pos.is_none() {
        sqlx::query_as::<_, PositionRow>(
            r#"SELECT id, portfolio_id, symbol, side, quantity, entry_price, current_price,
                      unrealized_pnl, realized_pnl, margin_required, status, settlement_date,
                      created_at, updated_at
               FROM simulation_position
               WHERE portfolio_id = $1 AND symbol = $2 AND side = $3 AND status = 'OPEN'"#,
        )
        .bind(portfolio.id)
        .bind(&body.symbol)
        .bind(target_side)
        .fetch_optional(&state.db)
        .await
        .unwrap_or(None)
    } else {
        None
    };

    let mult = if deriv { VN30F1M_MULTIPLIER } else { 1.0 };
    let notional = body.price * (body.quantity as f64) * mult;
    let fee_rate = if deriv { DERIVATIVE_FEE_RATE } else { EQUITY_FEE_RATE };
    let fee = round_money(notional * fee_rate);

    let mut reject_reason: Option<String> = None;
    if let Some(ref pos) = opp_pos {
        if !deriv {
            let pending_qty: i64 = sqlx::query_scalar::<_, Option<i64>>(
                r#"SELECT COALESCE(SUM(quantity), 0)::bigint FROM simulation_equity_settlement
                   WHERE portfolio_id = $1 AND symbol = $2 AND side = 'BUY' AND status = 'PENDING_T2'"#,
            )
            .bind(portfolio.id)
            .bind(&body.symbol)
            .fetch_one(&state.db)
            .await
            .unwrap_or(Some(0))
            .unwrap_or(0);
            let available = (pos.quantity - pending_qty).max(0);
            if body.quantity > available {
                reject_reason = Some(format!(
                    "Cannot sell {}; only {} settled available until T+2 settlement",
                    body.quantity, available
                ));
            }
        }
        if reject_reason.is_none() && body.quantity > pos.quantity {
            reject_reason = Some(format!(
                "Cannot reduce {}; open position holds {}",
                body.quantity, pos.quantity
            ));
        }
    } else if deriv {
        let margin = notional * DERIVATIVE_MARGIN_RATE;
        let required = margin + fee;
        if required > portfolio.cash_balance + 1e-6 {
            reject_reason = Some(format!(
                "Insufficient buying power: required {} > available {}",
                round_money(required),
                round_money(portfolio.cash_balance)
            ));
        }
    } else if !is_bullish {
        reject_reason = Some("No open position to sell; equities cannot be shorted".to_string());
    } else {
        let required = notional + fee;
        if required > portfolio.cash_balance + 1e-6 {
            reject_reason = Some(format!(
                "Insufficient buying power: required {} > available {}",
                round_money(required),
                round_money(portfolio.cash_balance)
            ));
        }
    }

    let now = Utc::now();
    let order_id = Uuid::new_v4();

    if let Some(reason) = reject_reason {
        let truncated: String = reason.chars().take(255).collect();
        match sqlx::query_as::<_, OrderRow>(
            r#"INSERT INTO simulation_order
               (id, portfolio_id, symbol, side, order_type, quantity, price, stop_price,
                filled_quantity, filled_price, fee, tax, status, reject_reason, created_at, updated_at)
               VALUES ($1, $2, $3, $4, $5, $6, $7, $8, 0, 0.0, 0.0, 0.0, 'REJECTED', $9, $10, $10)
               RETURNING id, portfolio_id, symbol, side, order_type, quantity, price, stop_price,
                         filled_quantity, filled_price, fee, tax, status, reject_reason,
                         source_signal_id, created_at, updated_at"#,
        )
        .bind(order_id)
        .bind(portfolio.id)
        .bind(&body.symbol)
        .bind(&side_norm)
        .bind(&order_type)
        .bind(body.quantity)
        .bind(body.price)
        .bind(body.stop_price)
        .bind(truncated)
        .bind(now)
        .fetch_one(&state.db)
        .await
        {
            Ok(o) => return (StatusCode::OK, Json(o)).into_response(),
            Err(e) => {
                return (
                    StatusCode::INTERNAL_SERVER_ERROR,
                    Json(serde_json::json!({ "detail": format!("Database error: {e}") })),
                )
                    .into_response();
            }
        }
    }

    if order_type != "MARKET" {
        match sqlx::query_as::<_, OrderRow>(
            r#"INSERT INTO simulation_order
               (id, portfolio_id, symbol, side, order_type, quantity, price, stop_price,
                filled_quantity, filled_price, fee, tax, status, created_at, updated_at)
               VALUES ($1, $2, $3, $4, $5, $6, $7, $8, 0, 0.0, 0.0, 0.0, 'PENDING', $9, $9)
               RETURNING id, portfolio_id, symbol, side, order_type, quantity, price, stop_price,
                         filled_quantity, filled_price, fee, tax, status, reject_reason,
                         source_signal_id, created_at, updated_at"#,
        )
        .bind(order_id)
        .bind(portfolio.id)
        .bind(&body.symbol)
        .bind(&side_norm)
        .bind(&order_type)
        .bind(body.quantity)
        .bind(body.price)
        .bind(body.stop_price)
        .bind(now)
        .fetch_one(&state.db)
        .await
        {
            Ok(o) => return (StatusCode::OK, Json(o)).into_response(),
            Err(e) => {
                return (
                    StatusCode::INTERNAL_SERVER_ERROR,
                    Json(serde_json::json!({ "detail": format!("Database error: {e}") })),
                )
                    .into_response();
            }
        }
    }

    // MARKET order immediate fill
    let tax = if opp_pos.is_some() && !deriv {
        round_money(notional * EQUITY_TAX_RATE)
    } else {
        0.0
    };
    let mut realized = 0.0;
    let vn_today = now.with_timezone(&Ho_Chi_Minh).date_naive();
    let settlement_due = SettlementService::get_settlement_exact_time(vn_today, 2).with_timezone(&Utc);
    let settlement_date = SettlementService::calculate_settlement_date(vn_today, 2);

    if let Some(pos) = opp_pos {
        let sign = if pos.side == "LONG" { 1.0 } else { -1.0 };
        let gross = (body.price - pos.entry_price) * (body.quantity as f64) * mult * sign;
        realized = round_money(gross - fee - tax);
        if deriv {
            let released = round_money(pos.margin_required * ((body.quantity as f64) / (pos.quantity as f64)));
            portfolio.margin_used = round_money(portfolio.margin_used - released);
            portfolio.cash_balance = round_money(portfolio.cash_balance + released + realized);
            let new_qty = pos.quantity - body.quantity;
            let new_margin = round_money(pos.margin_required - released);
            let new_status = if new_qty == 0 { "CLOSED" } else { "OPEN" };
            let new_unrealized = if new_qty == 0 {
                pos.unrealized_pnl
            } else {
                round_money((body.price - pos.entry_price) * (new_qty as f64) * mult * sign)
            };
            let _ = sqlx::query(
                r#"UPDATE simulation_position
                   SET quantity = $1, margin_required = $2, realized_pnl = $3, unrealized_pnl = $4,
                       current_price = $5, status = $6, updated_at = $7
                   WHERE id = $8"#,
            )
            .bind(new_qty)
            .bind(new_margin)
            .bind(round_money(pos.realized_pnl + realized))
            .bind(new_unrealized)
            .bind(body.price)
            .bind(new_status)
            .bind(now)
            .bind(pos.id)
            .execute(&state.db)
            .await;
        } else {
            let _ = sqlx::query(
                r#"INSERT INTO simulation_equity_settlement
                   (id, portfolio_id, symbol, side, quantity, price, bought_at, settlement_due, status, created_at)
                   VALUES ($1, $2, $3, 'SELL', $4, $5, $6, $7, 'PENDING_T2', $6)"#,
            )
            .bind(Uuid::new_v4())
            .bind(portfolio.id)
            .bind(&body.symbol)
            .bind(body.quantity)
            .bind(body.price)
            .bind(now)
            .bind(settlement_due)
            .execute(&state.db)
            .await;
            let new_qty = pos.quantity - body.quantity;
            let new_status = if new_qty == 0 { "CLOSED" } else { "OPEN" };
            let _ = sqlx::query(
                r#"UPDATE simulation_position
                   SET quantity = $1, realized_pnl = $2, current_price = $3, status = $4, updated_at = $5
                   WHERE id = $6"#,
            )
            .bind(new_qty)
            .bind(round_money(pos.realized_pnl + realized))
            .bind(body.price)
            .bind(new_status)
            .bind(now)
            .bind(pos.id)
            .execute(&state.db)
            .await;
        }
    } else {
        let margin_add = if deriv { notional * DERIVATIVE_MARGIN_RATE } else { 0.0 };
        if deriv {
            portfolio.cash_balance = round_money(portfolio.cash_balance - margin_add - fee);
            portfolio.margin_used = round_money(portfolio.margin_used + margin_add);
        } else {
            portfolio.cash_balance = round_money(portfolio.cash_balance - notional - fee);
        }
        if let Some(pos) = same_pos {
            let new_qty = pos.quantity + body.quantity;
            let new_entry = round4(
                (pos.entry_price * (pos.quantity as f64) + body.price * (body.quantity as f64))
                    / (new_qty as f64),
            );
            let sign = if pos.side == "LONG" { 1.0 } else { -1.0 };
            let new_unrealized = round_money((body.price - new_entry) * (new_qty as f64) * mult * sign);
            let _ = sqlx::query(
                r#"UPDATE simulation_position
                   SET quantity = $1, entry_price = $2, current_price = $3, unrealized_pnl = $4,
                       margin_required = $5, updated_at = $6
                   WHERE id = $7"#,
            )
            .bind(new_qty)
            .bind(new_entry)
            .bind(body.price)
            .bind(new_unrealized)
            .bind(round_money(pos.margin_required + margin_add))
            .bind(now)
            .bind(pos.id)
            .execute(&state.db)
            .await;
        } else {
            let s_date = if deriv { None } else { Some(settlement_date) };
            let _ = sqlx::query(
                r#"INSERT INTO simulation_position
                   (id, portfolio_id, symbol, side, quantity, entry_price, current_price,
                    unrealized_pnl, realized_pnl, margin_required, settlement_date, status, created_at, updated_at)
                   VALUES ($1, $2, $3, $4, $5, $6, $6, 0.0, 0.0, $7, $8, 'OPEN', $9, $9)"#,
            )
            .bind(Uuid::new_v4())
            .bind(portfolio.id)
            .bind(&body.symbol)
            .bind(target_side)
            .bind(body.quantity)
            .bind(body.price)
            .bind(round_money(margin_add))
            .bind(s_date)
            .bind(now)
            .execute(&state.db)
            .await;
        }
        if !deriv {
            let _ = sqlx::query(
                r#"INSERT INTO simulation_equity_settlement
                   (id, portfolio_id, symbol, side, quantity, price, bought_at, settlement_due, status, created_at)
                   VALUES ($1, $2, $3, 'BUY', $4, $5, $6, $7, 'PENDING_T2', $6)"#,
            )
            .bind(Uuid::new_v4())
            .bind(portfolio.id)
            .bind(&body.symbol)
            .bind(body.quantity)
            .bind(body.price)
            .bind(now)
            .bind(settlement_due)
            .execute(&state.db)
            .await;
        }
    }

    let order_res = sqlx::query_as::<_, OrderRow>(
        r#"INSERT INTO simulation_order
           (id, portfolio_id, symbol, side, order_type, quantity, price, stop_price,
            filled_quantity, filled_price, fee, tax, status, created_at, updated_at)
           VALUES ($1, $2, $3, $4, $5, $6, $7, $8, $6, $7, $9, $10, 'FILLED', $11, $11)
           RETURNING id, portfolio_id, symbol, side, order_type, quantity, price, stop_price,
                     filled_quantity, filled_price, fee, tax, status, reject_reason,
                     source_signal_id, created_at, updated_at"#,
    )
    .bind(order_id)
    .bind(portfolio.id)
    .bind(&body.symbol)
    .bind(&side_norm)
    .bind(&order_type)
    .bind(body.quantity)
    .bind(body.price)
    .bind(body.stop_price)
    .bind(fee)
    .bind(tax)
    .bind(now)
    .fetch_one(&state.db)
    .await;

    let _ = sqlx::query(
        r#"INSERT INTO simulation_trade
           (id, portfolio_id, order_id, symbol, side, quantity, price, fee, tax, realized_pnl, executed_at)
           VALUES ($1, $2, $3, $4, $5, $6, $7, $8, $9, $10, $11)"#,
    )
    .bind(Uuid::new_v4())
    .bind(portfolio.id)
    .bind(order_id)
    .bind(&body.symbol)
    .bind(&side_norm)
    .bind(body.quantity)
    .bind(body.price)
    .bind(fee)
    .bind(tax)
    .bind(realized)
    .bind(now)
    .execute(&state.db)
    .await;

    let open_unrealized: f64 = sqlx::query_scalar::<_, Option<f64>>(
        r#"SELECT COALESCE(SUM(unrealized_pnl), 0.0) FROM simulation_position WHERE portfolio_id = $1 AND status = 'OPEN'"#,
    )
    .bind(portfolio.id)
    .fetch_one(&state.db)
    .await
    .unwrap_or(Some(0.0))
    .unwrap_or(0.0);

    let new_equity = round_money(portfolio.cash_balance + portfolio.margin_used + open_unrealized);
    let _ = sqlx::query(
        r#"UPDATE simulation_portfolio SET cash_balance = $1, margin_used = $2, equity = $3, updated_at = $4 WHERE id = $5"#,
    )
    .bind(portfolio.cash_balance)
    .bind(portfolio.margin_used)
    .bind(new_equity)
    .bind(now)
    .bind(portfolio.id)
    .execute(&state.db)
    .await;

    match order_res {
        Ok(o) => (StatusCode::OK, Json(o)).into_response(),
        Err(e) => (
            StatusCode::INTERNAL_SERVER_ERROR,
            Json(serde_json::json!({ "detail": format!("Database error: {e}") })),
        )
            .into_response(),
    }
}

pub async fn close_position(
    State(state): State<AppState>,
    CurrentUser(user): CurrentUser,
    Path(position_id): Path<Uuid>,
    Json(body): Json<PositionCloseRequest>,
) -> impl IntoResponse {
    let pos = match sqlx::query_as::<_, PositionRow>(
        r#"SELECT id, portfolio_id, symbol, side, quantity, entry_price, current_price,
                  unrealized_pnl, realized_pnl, margin_required, status, settlement_date,
                  created_at, updated_at
           FROM simulation_position WHERE id = $1"#,
    )
    .bind(position_id)
    .fetch_optional(&state.db)
    .await
    {
        Ok(Some(p)) => p,
        Ok(None) => {
            return (
                StatusCode::NOT_FOUND,
                Json(serde_json::json!({ "detail": "Position not found" })),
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

    let mut portfolio = match fetch_owned_portfolio(&state.db, pos.portfolio_id, user.id).await {
        Ok(p) => p,
        Err(resp) => return resp,
    };

    if body.quantity <= 0 || body.quantity > pos.quantity {
        return (
            StatusCode::UNPROCESSABLE_ENTITY,
            Json(serde_json::json!({ "detail": format!("Cannot close {} of position holding {}", body.quantity, pos.quantity) })),
        )
            .into_response();
    }

    let deriv = is_derivative(&pos.symbol);
    let mult = if deriv { VN30F1M_MULTIPLIER } else { 1.0 };
    let notional = body.price * (body.quantity as f64) * mult;
    let fee = round_money(notional * if deriv { DERIVATIVE_FEE_RATE } else { EQUITY_FEE_RATE });
    let tax = if deriv { 0.0 } else { round_money(notional * EQUITY_TAX_RATE) };
    let sign = if pos.side == "LONG" { 1.0 } else { -1.0 };
    let gross = (body.price - pos.entry_price) * (body.quantity as f64) * mult * sign;
    let realized = round_money(gross - fee - tax);
    let now = Utc::now();

    if deriv {
        let released = round_money(pos.margin_required * ((body.quantity as f64) / (pos.quantity as f64)));
        portfolio.margin_used = round_money(portfolio.margin_used - released);
        portfolio.cash_balance = round_money(portfolio.cash_balance + released + realized);
        let new_qty = pos.quantity - body.quantity;
        let new_status = if new_qty == 0 { "CLOSED" } else { "OPEN" };
        let _ = sqlx::query(
            r#"UPDATE simulation_position
               SET quantity = $1, margin_required = $2, realized_pnl = $3, current_price = $4, status = $5, updated_at = $6
               WHERE id = $7"#,
        )
        .bind(new_qty)
        .bind(round_money(pos.margin_required - released))
        .bind(round_money(pos.realized_pnl + realized))
        .bind(body.price)
        .bind(new_status)
        .bind(now)
        .bind(pos.id)
        .execute(&state.db)
        .await;
    } else {
        let new_qty = pos.quantity - body.quantity;
        let new_status = if new_qty == 0 { "CLOSED" } else { "OPEN" };
        let _ = sqlx::query(
            r#"UPDATE simulation_position
               SET quantity = $1, realized_pnl = $2, current_price = $3, status = $4, updated_at = $5
               WHERE id = $6"#,
        )
        .bind(new_qty)
        .bind(round_money(pos.realized_pnl + realized))
        .bind(body.price)
        .bind(new_status)
        .bind(now)
        .bind(pos.id)
        .execute(&state.db)
        .await;
    }

    let trade_side = if pos.side == "LONG" { "SELL" } else { "BUY" };
    let trade_res = sqlx::query_as::<_, TradeRow>(
        r#"INSERT INTO simulation_trade
           (id, portfolio_id, order_id, symbol, side, quantity, price, fee, tax, realized_pnl, executed_at)
           VALUES ($1, $2, NULL, $3, $4, $5, $6, $7, $8, $9, $10)
           RETURNING id, portfolio_id, order_id, symbol, side, quantity, price, fee, tax, realized_pnl, executed_at"#,
    )
    .bind(Uuid::new_v4())
    .bind(portfolio.id)
    .bind(&pos.symbol)
    .bind(trade_side)
    .bind(body.quantity)
    .bind(body.price)
    .bind(fee)
    .bind(tax)
    .bind(realized)
    .bind(now)
    .fetch_one(&state.db)
    .await;

    let open_unrealized: f64 = sqlx::query_scalar::<_, Option<f64>>(
        r#"SELECT COALESCE(SUM(unrealized_pnl), 0.0) FROM simulation_position WHERE portfolio_id = $1 AND status = 'OPEN'"#,
    )
    .bind(portfolio.id)
    .fetch_one(&state.db)
    .await
    .unwrap_or(Some(0.0))
    .unwrap_or(0.0);

    let new_equity = round_money(portfolio.cash_balance + portfolio.margin_used + open_unrealized);
    let _ = sqlx::query(
        r#"UPDATE simulation_portfolio SET cash_balance = $1, margin_used = $2, equity = $3, updated_at = $4 WHERE id = $5"#,
    )
    .bind(portfolio.cash_balance)
    .bind(portfolio.margin_used)
    .bind(new_equity)
    .bind(now)
    .bind(portfolio.id)
    .execute(&state.db)
    .await;

    match trade_res {
        Ok(t) => (StatusCode::OK, Json(t)).into_response(),
        Err(e) => (
            StatusCode::INTERNAL_SERVER_ERROR,
            Json(serde_json::json!({ "detail": format!("Database error: {e}") })),
        )
            .into_response(),
    }
}

#[derive(Debug, Deserialize)]
pub struct AlphaBasketsQuery {
    pub horizon: Option<String>,
    pub record_journal: Option<bool>,
}

#[derive(Debug, Deserialize)]
pub struct AlphaAllocatePayload {
    pub horizon: String,
}

#[derive(Debug, Serialize, Clone)]
pub struct AlphaCriterionDto {
    pub key: String,
    pub label: String,
    pub passed: bool,
    pub value: Option<f64>,
    pub threshold: Option<f64>,
}

#[derive(Debug, Serialize, Clone)]
pub struct AlphaTickerDto {
    pub symbol: String,
    pub horizon: String,
    pub alpha_score: f64,
    pub criteria: Vec<AlphaCriterionDto>,
}

pub async fn process_settlement_batch(
    State(state): State<AppState>,
    CurrentUser(_user): CurrentUser,
) -> impl IntoResponse {
    let now = Utc::now();
    let due_rows = sqlx::query(
        r#"SELECT id, portfolio_id, side, cash_delta::float8 AS cash_delta
           FROM simulation_equity_settlement
           WHERE status = 'PENDING_T2' AND settlement_at <= $1"#,
    )
    .bind(now)
    .fetch_all(&state.db)
    .await
    .unwrap_or_default();

    let mut settled_count = 0usize;
    for r in due_rows {
        let id: Uuid = sqlx::Row::get(&r, "id");
        let portfolio_id: Uuid = sqlx::Row::get(&r, "portfolio_id");
        let side: String = sqlx::Row::get(&r, "side");
        let cash_delta: f64 = sqlx::Row::get(&r, "cash_delta");

        if side == "SELL" && cash_delta > 0.0 {
            let _ = sqlx::query(
                r#"UPDATE simulation_portfolio
                   SET cash_balance = cash_balance + $1,
                       equity = equity + $1,
                       updated_at = $2
                   WHERE id = $3"#,
            )
            .bind(cash_delta)
            .bind(now)
            .bind(portfolio_id)
            .execute(&state.db)
            .await;
        }

        if sqlx::query(
            r#"UPDATE simulation_equity_settlement
               SET status = 'SETTLED', settled_at = $1, updated_at = $1
               WHERE id = $2"#,
        )
        .bind(now)
        .bind(id)
        .execute(&state.db)
        .await
        .is_ok()
        {
            settled_count += 1;
        }
    }

    (
        StatusCode::OK,
        Json(serde_json::json!({ "settled": settled_count })),
    )
        .into_response()
}

async fn screen_alpha_baskets(
    db: &sqlx::PgPool,
    horizon: &str,
    record_journal: bool,
) -> std::collections::HashMap<String, Vec<AlphaTickerDto>> {
    let mut baskets: std::collections::HashMap<String, Vec<AlphaTickerDto>> =
        std::collections::HashMap::new();
    let active_horizons: Vec<&str> = match horizon {
        "weekly" => vec!["weekly"],
        "monthly" => vec!["monthly"],
        "quarterly" => vec!["quarterly"],
        _ => vec!["weekly", "monthly", "quarterly"],
    };

    let symbols: Vec<String> = sqlx::query_scalar(
        r#"SELECT symbol FROM stock_symbol
           WHERE is_active = true AND asset_type IN ('stock', 'EQUITY')
             AND exchange IN ('HOSE', 'HNX', 'UPCOM')
           ORDER BY symbol ASC
           LIMIT 150"#,
    )
    .fetch_all(db)
    .await
    .unwrap_or_default();

    let mut weekly_list = Vec::new();
    let mut monthly_list = Vec::new();
    let mut quarterly_list = Vec::new();

    for sym in &symbols {
        let bars = sqlx::query(
            r#"SELECT close::float8 AS close, COALESCE(volume::float8, 0.0) AS volume,
                      high::float8 AS high, low::float8 AS low
               FROM stock_ohlcv_daily
               WHERE symbol = $1
               ORDER BY trading_date DESC
               LIMIT 65"#,
        )
        .bind(sym)
        .fetch_all(db)
        .await
        .unwrap_or_default();

        if bars.len() < 20 {
            continue;
        }
        let latest_close: f64 = sqlx::Row::get(&bars[0], "close");
        let latest_vol: f64 = sqlx::Row::get(&bars[0], "volume");
        let avg_vol_20: f64 = bars
            .iter()
            .take(20)
            .map(|r| sqlx::Row::get::<f64, _>(r, "volume"))
            .sum::<f64>()
            / 20.0;
        let avg_val_20: f64 = bars
            .iter()
            .take(20)
            .map(|r| {
                sqlx::Row::get::<f64, _>(r, "close") * sqlx::Row::get::<f64, _>(r, "volume")
            })
            .sum::<f64>()
            / 20.0;
        let sma20: f64 = bars
            .iter()
            .take(20)
            .map(|r| sqlx::Row::get::<f64, _>(r, "close"))
            .sum::<f64>()
            / 20.0;

        if active_horizons.contains(&"weekly") && avg_vol_20 > 0.0 {
            let vol_mult = latest_vol / avg_vol_20;
            let c1 = vol_mult >= 2.0;
            let c2 = avg_val_20 >= 15_000_000_000.0;
            let c3 = latest_close > sma20;
            if c1 && c2 && c3 {
                let score = ((vol_mult / 2.0) * 50.0 + ((latest_close / sma20 - 1.0) * 500.0))
                    .clamp(0.0, 100.0);
                weekly_list.push(AlphaTickerDto {
                    symbol: sym.clone(),
                    horizon: "weekly".to_string(),
                    alpha_score: (score * 100.0).round() / 100.0,
                    criteria: vec![
                        AlphaCriterionDto {
                            key: "vol_surge".to_string(),
                            label: "Volume Surge >= 2.0x".to_string(),
                            passed: c1,
                            value: Some((vol_mult * 100.0).round() / 100.0),
                            threshold: Some(2.0),
                        },
                        AlphaCriterionDto {
                            key: "liquidity".to_string(),
                            label: "Avg Value >= 15B VND".to_string(),
                            passed: c2,
                            value: Some(avg_val_20),
                            threshold: Some(15_000_000_000.0),
                        },
                        AlphaCriterionDto {
                            key: "above_sma20".to_string(),
                            label: "Close > SMA20".to_string(),
                            passed: c3,
                            value: Some(latest_close),
                            threshold: Some(sma20),
                        },
                    ],
                });
            }
        }

        if active_horizons.contains(&"monthly") && bars.len() >= 60 {
            let oldest_close: f64 = sqlx::Row::get(&bars[59], "close");
            let ret_60d = if oldest_close > 0.0 {
                (latest_close / oldest_close - 1.0) * 100.0
            } else {
                0.0
            };
            let max_h = bars
                .iter()
                .take(10)
                .map(|r| sqlx::Row::get::<f64, _>(r, "high"))
                .fold(0.0_f64, f64::max);
            let min_l = bars
                .iter()
                .take(10)
                .map(|r| sqlx::Row::get::<f64, _>(r, "low"))
                .fold(f64::MAX, f64::min);
            let vcp_range = if max_h > 0.0 { (max_h - min_l) / max_h } else { 1.0 };
            if ret_60d > 10.0 && vcp_range <= 0.08 && avg_val_20 >= 15_000_000_000.0 {
                let score = (60.0 + ret_60d.min(40.0)).clamp(0.0, 100.0);
                monthly_list.push(AlphaTickerDto {
                    symbol: sym.clone(),
                    horizon: "monthly".to_string(),
                    alpha_score: (score * 100.0).round() / 100.0,
                    criteria: vec![
                        AlphaCriterionDto {
                            key: "momentum_60d".to_string(),
                            label: "60d Return > 10%".to_string(),
                            passed: true,
                            value: Some((ret_60d * 100.0).round() / 100.0),
                            threshold: Some(10.0),
                        },
                        AlphaCriterionDto {
                            key: "vcp".to_string(),
                            label: "VCP Contraction <= 8%".to_string(),
                            passed: true,
                            value: Some((vcp_range * 10000.0).round() / 10000.0),
                            threshold: Some(0.08),
                        },
                    ],
                });
            }
        }
    }

    if active_horizons.contains(&"quarterly") {
        let ratio_rows = sqlx::query(
            r#"SELECT DISTINCT ON (symbol) symbol, roe::float8 AS roe,
                      debt_to_equity::float8 AS de, pe::float8 AS pe
               FROM financial_ratio
               WHERE roe >= 15.0 AND COALESCE(debt_to_equity, 0.0) <= 1.5
               ORDER BY symbol, fiscal_year DESC, fiscal_quarter DESC
               LIMIT 30"#,
        )
        .fetch_all(db)
        .await
        .unwrap_or_default();

        for r in ratio_rows {
            let sym: String = sqlx::Row::get(&r, "symbol");
            let roe: f64 = sqlx::Row::get(&r, "roe");
            let de: f64 = sqlx::Row::get::<Option<f64>, _>(&r, "de").unwrap_or(0.0);
            let pe: Option<f64> = sqlx::Row::get(&r, "pe");
            let score = (50.0 + (roe - 15.0).min(30.0) + (1.5 - de) * 10.0).clamp(0.0, 100.0);
            quarterly_list.push(AlphaTickerDto {
                symbol: sym,
                horizon: "quarterly".to_string(),
                alpha_score: (score * 100.0).round() / 100.0,
                criteria: vec![
                    AlphaCriterionDto {
                        key: "roe".to_string(),
                        label: "ROE >= 15%".to_string(),
                        passed: true,
                        value: Some(roe),
                        threshold: Some(15.0),
                    },
                    AlphaCriterionDto {
                        key: "de".to_string(),
                        label: "D/E <= 1.5".to_string(),
                        passed: true,
                        value: Some(de),
                        threshold: Some(1.5),
                    },
                    AlphaCriterionDto {
                        key: "pe".to_string(),
                        label: "P/E Valuation".to_string(),
                        passed: pe.map(|v| v > 0.0 && v < 25.0).unwrap_or(false),
                        value: pe,
                        threshold: Some(25.0),
                    },
                ],
            });
        }
    }

    weekly_list.sort_by(|a, b| b.alpha_score.total_cmp(&a.alpha_score));
    monthly_list.sort_by(|a, b| b.alpha_score.total_cmp(&a.alpha_score));
    quarterly_list.sort_by(|a, b| b.alpha_score.total_cmp(&a.alpha_score));

    weekly_list.truncate(10);
    monthly_list.truncate(10);
    quarterly_list.truncate(10);

    if active_horizons.contains(&"weekly") {
        baskets.insert("weekly".to_string(), weekly_list);
    }
    if active_horizons.contains(&"monthly") {
        baskets.insert("monthly".to_string(), monthly_list);
    }
    if active_horizons.contains(&"quarterly") {
        baskets.insert("quarterly".to_string(), quarterly_list);
    }

    if record_journal {
        let now = Utc::now();
        for (h_key, items) in &baskets {
            for item in items {
                let _ = sqlx::query(
                    r#"INSERT INTO forecast_journal (
                           id, symbol, horizon, predicted_at, predicted_value,
                           predicted_direction, engine_weights, model_version,
                           parameter_snapshot, status, created_at, updated_at
                       ) VALUES ($1, $2, $3, $4, $5, 'BULLISH', $6, 'alpha-screener-v1', $7, 'pending', $4, $4)"#,
                )
                .bind(Uuid::new_v4())
                .bind(&item.symbol)
                .bind(h_key.to_uppercase())
                .bind(now)
                .bind(item.alpha_score)
                .bind(serde_json::json!({ "alpha_screener": 1.0 }))
                .bind(serde_json::json!({ "alpha_score": item.alpha_score }))
                .execute(db)
                .await;
            }
        }
    }

    baskets
}

pub async fn get_alpha_baskets(
    State(state): State<AppState>,
    CurrentUser(_user): CurrentUser,
    Query(q): Query<AlphaBasketsQuery>,
) -> impl IntoResponse {
    let horizon = q.horizon.unwrap_or_else(|| "all".to_string());
    if !matches!(horizon.as_str(), "all" | "weekly" | "monthly" | "quarterly") {
        return (
            StatusCode::UNPROCESSABLE_ENTITY,
            Json(serde_json::json!({
                "detail": format!("Invalid horizon: '{horizon}'. Must be one of: all, weekly, monthly, quarterly")
            })),
        )
            .into_response();
    }
    let baskets =
        screen_alpha_baskets(&state.db, &horizon, q.record_journal.unwrap_or(false)).await;
    (
        StatusCode::OK,
        Json(serde_json::json!({
            "horizon": horizon,
            "baskets": baskets,
        })),
    )
        .into_response()
}

pub async fn allocate_alpha_basket(
    State(state): State<AppState>,
    CurrentUser(user): CurrentUser,
    Path(portfolio_id): Path<Uuid>,
    Json(payload): Json<AlphaAllocatePayload>,
) -> impl IntoResponse {
    if !matches!(payload.horizon.as_str(), "weekly" | "monthly" | "quarterly") {
        return (
            StatusCode::UNPROCESSABLE_ENTITY,
            Json(serde_json::json!({ "detail": "Invalid basket horizon" })),
        )
            .into_response();
    }

    let portfolio = match fetch_owned_portfolio(&state.db, portfolio_id, user.id).await {
        Ok(p) => p,
        Err(resp) => return resp,
    };

    let baskets = screen_alpha_baskets(&state.db, &payload.horizon, false).await;
    let basket = baskets.get(&payload.horizon).cloned().unwrap_or_default();
    if basket.is_empty() {
        return (
            StatusCode::UNPROCESSABLE_ENTITY,
            Json(serde_json::json!({ "detail": "No source-backed basket is available" })),
        )
            .into_response();
    }

    let mut prices = Vec::with_capacity(basket.len());
    for item in &basket {
        let price = sqlx::query_scalar::<_, f64>(
            "SELECT close::float8 FROM stock_ohlcv_daily WHERE symbol = $1 ORDER BY trading_date DESC LIMIT 1",
        )
        .bind(&item.symbol)
        .fetch_optional(&state.db)
        .await
        .ok()
        .flatten();

        match price {
            Some(p) if p > 0.0 => prices.push((item.symbol.clone(), p)),
            _ => {
                return (
                    StatusCode::UNPROCESSABLE_ENTITY,
                    Json(serde_json::json!({ "detail": format!("No source price for {}", item.symbol) })),
                )
                    .into_response();
            }
        }
    }

    let alloc = portfolio.cash_balance / (prices.len() as f64);
    let mut created_orders = Vec::new();
    let now = Utc::now();

    for (sym, price) in &prices {
        let qty = (alloc / price).floor() as i64;
        if qty < 1 {
            return (
                StatusCode::UNPROCESSABLE_ENTITY,
                Json(serde_json::json!({ "detail": "Insufficient virtual balance for equal-weight allocation" })),
            )
                .into_response();
        }
        let order_id = Uuid::new_v4();
        let row = sqlx::query_as::<_, OrderRow>(
            r#"INSERT INTO simulation_order (
                   id, portfolio_id, symbol, side, order_type, quantity, price,
                   status, filled_quantity, filled_price, fee, tax, created_at, updated_at
               ) VALUES ($1, $2, $3, 'BUY', 'LO', $4, $5, 'FILLED', $4, $5, $6, 0.0, $7, $7)
               RETURNING id, portfolio_id, symbol, side, order_type, quantity, price,
                         stop_price, status, filled_quantity, filled_price, fee, tax,
                         reject_reason, created_at, updated_at"#,
        )
        .bind(order_id)
        .bind(portfolio.id)
        .bind(sym)
        .bind(qty)
        .bind(price)
        .bind(round_money(price * (qty as f64) * EQUITY_FEE_RATE))
        .bind(now)
        .fetch_one(&state.db)
        .await;

        if let Ok(o) = row {
            created_orders.push(o);
        }
    }

    (StatusCode::OK, Json(created_orders)).into_response()
}


