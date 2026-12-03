use axum::{
    extract::{Path, Query, State},
    http::StatusCode,
    response::IntoResponse,
    Json,
};
use base64::{engine::general_purpose::STANDARD as B64, Engine as _};
use chrono::Utc;
use chrono_tz::Asia::Ho_Chi_Minh;
use hmac::{Hmac, Mac};
use serde::Deserialize;
use serde_json::json;
use sha2::Sha256;
use uuid::Uuid;

use crate::{auth::CurrentUser, market_client, AppState};

type HmacSha256 = Hmac<Sha256>;

#[derive(Debug, Deserialize)]
pub struct DnseOhlcQuery {
    pub symbol: String,
    pub resolution: Option<String>,
    pub from: i64,
    pub to: i64,
    #[serde(rename = "type")]
    pub sec_type: Option<String>,
}

pub async fn get_dnse_ohlc(
    State(state): State<AppState>,
    Query(q): Query<DnseOhlcQuery>,
) -> impl IntoResponse {
    let api_key = std::env::var("DNSE_API_KEY").unwrap_or_default();
    let api_secret = std::env::var("DNSE_API_SECRET").unwrap_or_default();
    if api_key.trim().is_empty() || api_secret.trim().is_empty() {
        return (
            StatusCode::SERVICE_UNAVAILABLE,
            Json(json!({ "detail": "DNSE API credentials are not configured on server" })),
        )
            .into_response();
    }

    let now_vn = Utc::now().with_timezone(&Ho_Chi_Minh);
    let date_val = now_vn.format("%a, %d %b %Y %H:%M:%S GMT+7").to_string();
    let nonce = Uuid::new_v4().simple().to_string();
    let date_header = "X-Aux-Date";
    let signing_str = format!(
        "(request-target): get /price/ohlc\n{}: {}\nnonce: {}",
        date_header.to_lowercase(),
        date_val,
        nonce
    );

    let Ok(mut mac) = HmacSha256::new_from_slice(api_secret.as_bytes()) else {
        return (
            StatusCode::INTERNAL_SERVER_ERROR,
            Json(json!({ "detail": "Invalid DNSE secret" })),
        )
            .into_response();
    };
    mac.update(signing_str.as_bytes());
    let sig_b64 = B64.encode(mac.finalize().into_bytes());
    let sig_header = format!(
        r#"Signature keyId="{api_key}",algorithm="hmac-sha256",headers="(request-target) x-aux-date nonce",signature="{sig_b64}",nonce="{nonce}""#
    );

    let resolution = q.resolution.unwrap_or_else(|| "1".to_string());
    let sec_type = q.sec_type.unwrap_or_else(|| "DERIVATIVE".to_string());
    let symbol = q.symbol.trim().to_uppercase();

    let url = format!(
        "https://openapi.dnse.com.vn/price/ohlc?symbol={}&resolution={}&from={}&to={}&type={}",
        symbol, resolution, q.from, q.to, sec_type
    );

    match state
        .http
        .get(&url)
        .header(date_header, date_val)
        .header("X-Signature", sig_header)
        .header("x-api-key", api_key)
        .header("Accept", "application/json")
        .send()
        .await
    {
        Ok(resp) => {
            let status =
                StatusCode::from_u16(resp.status().as_u16()).unwrap_or(StatusCode::BAD_GATEWAY);
            let body: serde_json::Value = resp.json().await.unwrap_or_else(|_| json!({}));
            (status, Json(body)).into_response()
        }
        Err(e) => (
            StatusCode::BAD_GATEWAY,
            Json(json!({ "detail": format!("DNSE upstream error: {e}") })),
        )
            .into_response(),
    }
}

pub async fn get_dnse_market_breadth(
    State(state): State<AppState>,
    CurrentUser(_user): CurrentUser,
    Path(index_code): Path<String>,
) -> impl IntoResponse {
    match market_client::fetch_dnse_market_breadth(&state.http, index_code).await {
        Ok(val) => (StatusCode::OK, Json(val)).into_response(),
        Err(e) => (StatusCode::BAD_GATEWAY, Json(json!({ "detail": e }))).into_response(),
    }
}
