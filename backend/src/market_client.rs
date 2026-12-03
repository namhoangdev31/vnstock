use base64::{engine::general_purpose::STANDARD as B64, Engine as _};
use chrono::{DateTime, NaiveDate, TimeZone, Utc};
use chrono_tz::Asia::Ho_Chi_Minh;
use hmac::{Hmac, Mac};
use reqwest::header::{HeaderMap, HeaderValue, ACCEPT, CACHE_CONTROL, CONTENT_TYPE, ORIGIN, REFERER, USER_AGENT};
use serde_json::{json, Value};
use sha2::Sha256;
use uuid::Uuid;

use crate::domain::indicators::py_round;

type HmacSha256 = Hmac<Sha256>;

const BROWSER_UA: &str = "Mozilla/5.0 (Macintosh; Intel Mac OS X 10_15_7) AppleWebKit/537.36 (KHTML, like Gecko) Chrome/131.0.0.0 Safari/537.36";

fn vci_headers() -> HeaderMap {
    let mut headers = HeaderMap::new();
    headers.insert(USER_AGENT, HeaderValue::from_static(BROWSER_UA));
    headers.insert(ACCEPT, HeaderValue::from_static("application/json, text/plain, */*"));
    headers.insert(CONTENT_TYPE, HeaderValue::from_static("application/json"));
    headers.insert(CACHE_CONTROL, HeaderValue::from_static("no-cache"));
    headers.insert(REFERER, HeaderValue::from_static("https://trading.vietcap.com.vn/"));
    headers.insert(ORIGIN, HeaderValue::from_static("https://trading.vietcap.com.vn/"));
    headers
}

pub fn runtime_status() -> Value {
    json!({
        "available": true,
        "runtime": "pure-rust",
        "python_required": false,
        "sources": ["VCI", "DNSE"],
    })
}

fn is_index_or_derivative(symbol: &str) -> bool {
    let s = symbol.trim().to_uppercase();
    matches!(
        s.as_str(),
        "VNINDEX" | "VN30" | "HNXINDEX" | "HNX" | "HNX30" | "UPCOM" | "UPCOMINDEX" | "VN100"
    ) || s.starts_with("VN30F")
        || s.starts_with("41I")
        || s.starts_with("41B")
}

/// Fetch all listed symbols directly from Vietcap VCI API (`GET /api/price/symbols/getAll`).
pub async fn fetch_vnstock_symbols(
    http: &reqwest::Client,
    exchange: Option<String>,
) -> Result<Value, String> {
    let url = "https://trading.vietcap.com.vn/api/price/symbols/getAll";
    let resp = http
        .get(url)
        .headers(vci_headers())
        .send()
        .await
        .map_err(|e| format!("VCI symbols HTTP error: {e}"))?;

    if !resp.status().is_success() {
        return Err(format!("VCI symbols returned HTTP {}", resp.status()));
    }

    let raw: Value = resp
        .json()
        .await
        .map_err(|e| format!("VCI symbols JSON decode error: {e}"))?;

    let ex_filter = exchange.map(|e| e.trim().to_uppercase()).filter(|s| !s.is_empty());
    let mut out = Vec::new();
    if let Some(arr) = raw.as_array() {
        for item in arr {
            let symbol = item
                .get("symbol")
                .and_then(|v| v.as_str())
                .unwrap_or("")
                .trim()
                .to_uppercase();
            if symbol.is_empty() {
                continue;
            }
            let board = item
                .get("board")
                .or_else(|| item.get("exchange"))
                .and_then(|v| v.as_str())
                .unwrap_or("HOSE")
                .trim()
                .to_uppercase();
            if let Some(ref ex) = ex_filter
                && &board != ex
            {
                continue;
            }
            let organ_name = item
                .get("organName")
                .or_else(|| item.get("organ_name"))
                .and_then(|v| v.as_str())
                .map(str::to_string);
            let sym_type = item
                .get("type")
                .and_then(|v| v.as_str())
                .unwrap_or("STOCK");

            out.push(json!({
                "symbol": symbol,
                "exchange": board,
                "organ_name": organ_name,
                "type": sym_type,
            }));
        }
    }

    Ok(Value::Array(out))
}

/// Fetch OHLCV history bars directly from Vietcap VCI `gap-chart` API.
pub async fn fetch_vnstock_quote_history(
    http: &reqwest::Client,
    symbol: String,
    start: String,
    end: String,
    interval: String,
) -> Result<Value, String> {
    let sym = symbol.trim().to_uppercase();
    let vci_sym = match sym.as_str() {
        "VNINDEX" => "VNINDEX",
        "HNXINDEX" => "HNXIndex",
        "UPCOMINDEX" => "HNXUpcomIndex",
        _ => sym.as_str(),
    };

    let start_date = NaiveDate::parse_from_str(start.trim(), "%Y-%m-%d")
        .map_err(|e| format!("Invalid start date '{start}': {e}"))?;
    let end_date = NaiveDate::parse_from_str(end.trim(), "%Y-%m-%d")
        .map_err(|e| format!("Invalid end date '{end}': {e}"))?;
    if start_date > end_date {
        return Err("start date must not be after end date".to_string());
    }

    let end_dt = (end_date + chrono::Duration::days(1))
        .and_hms_opt(0, 0, 0)
        .ok_or_else(|| "Invalid end datetime".to_string())?;
    let end_stamp = Ho_Chi_Minh
        .from_local_datetime(&end_dt)
        .single()
        .map(|dt| dt.timestamp())
        .unwrap_or_else(|| Utc::now().timestamp());

    let cal_days = (end_date - start_date).num_days().max(1);
    let (time_frame, count_back) = match interval.trim() {
        "1m" | "5m" | "15m" | "30m" => ("ONE_MINUTE", (cal_days * 260).clamp(100, 5000)),
        "1H" | "1h" => ("ONE_HOUR", (cal_days * 6).clamp(20, 2000)),
        _ => ("ONE_DAY", (cal_days + 5).clamp(10, 2000)),
    };

    let payload = json!({
        "timeFrame": time_frame,
        "symbols": [vci_sym],
        "to": end_stamp,
        "countBack": count_back,
    });

    let resp = http
        .post("https://trading.vietcap.com.vn/api/chart/OHLCChart/gap-chart")
        .headers(vci_headers())
        .json(&payload)
        .send()
        .await
        .map_err(|e| format!("VCI quote HTTP error: {e}"))?;

    if !resp.status().is_success() {
        return Err(format!("VCI quote returned HTTP {}", resp.status()));
    }

    let raw: Value = resp
        .json()
        .await
        .map_err(|e| format!("VCI quote JSON decode error: {e}"))?;

    let list = if let Some(arr) = raw.as_array() {
        arr
    } else if let Some(arr) = raw.get("data").and_then(|v| v.as_array()) {
        arr
    } else {
        return Ok(json!([]));
    };

    let Some(first) = list.first() else {
        return Ok(json!([]));
    };

    let ts = first.get("t").and_then(|v| v.as_array()).cloned().unwrap_or_default();
    let opens = first.get("o").and_then(|v| v.as_array()).cloned().unwrap_or_default();
    let highs = first.get("h").and_then(|v| v.as_array()).cloned().unwrap_or_default();
    let lows = first.get("l").and_then(|v| v.as_array()).cloned().unwrap_or_default();
    let closes = first.get("c").and_then(|v| v.as_array()).cloned().unwrap_or_default();
    let vols = first.get("v").and_then(|v| v.as_array()).cloned().unwrap_or_default();

    let scale = if is_index_or_derivative(&sym) { 1.0 } else { 1000.0 };
    let n = ts.len().min(opens.len()).min(highs.len()).min(lows.len()).min(closes.len()).min(vols.len());
    let mut records = Vec::with_capacity(n);

    for i in 0..n {
        let sec = ts[i]
            .as_i64()
            .or_else(|| ts[i].as_str().and_then(|s| s.parse::<i64>().ok()))
            .unwrap_or(0);
        let Some(dt_utc) = DateTime::from_timestamp(sec, 0) else {
            continue;
        };
        let dt_vn = dt_utc.with_timezone(&Ho_Chi_Minh);
        let d_vn = dt_vn.date_naive();
        if d_vn < start_date || d_vn > end_date {
            continue;
        }
        let time_str = if time_frame == "ONE_DAY" {
            d_vn.format("%Y-%m-%d").to_string()
        } else {
            dt_vn.to_rfc3339()
        };

        let o = py_round(opens[i].as_f64().unwrap_or(0.0) / scale, 2);
        let h = py_round(highs[i].as_f64().unwrap_or(0.0) / scale, 2);
        let l = py_round(lows[i].as_f64().unwrap_or(0.0) / scale, 2);
        let c = py_round(closes[i].as_f64().unwrap_or(0.0) / scale, 2);
        let v = vols[i].as_i64().unwrap_or_else(|| vols[i].as_f64().unwrap_or(0.0) as i64);

        records.push(json!({
            "time": time_str,
            "open": o,
            "high": h,
            "low": l,
            "close": c,
            "volume": v,
        }));
    }

    Ok(Value::Array(records))
}

/// Fetch financial statements or statistics directly from Vietcap IQ REST API.
pub async fn fetch_vnstock_financials(
    http: &reqwest::Client,
    symbol: String,
    report_type: String,
    period: String,
) -> Result<Value, String> {
    let sym = symbol.trim().to_uppercase();
    let url = match report_type.as_str() {
        "ratio" => format!(
            "https://iq.vietcap.com.vn/api/iq-insight-service/v1/company/{sym}/statistics-financial"
        ),
        "balance_sheet" => format!(
            "https://iq.vietcap.com.vn/api/iq-insight-service/v1/company/{sym}/financial-statement?section=BALANCE_SHEET"
        ),
        "cash_flow" => format!(
            "https://iq.vietcap.com.vn/api/iq-insight-service/v1/company/{sym}/financial-statement?section=CASH_FLOW"
        ),
        _ => format!(
            "https://iq.vietcap.com.vn/api/iq-insight-service/v1/company/{sym}/financial-statement?section=INCOME_STATEMENT"
        ),
    };

    let resp = http
        .get(&url)
        .headers(vci_headers())
        .send()
        .await
        .map_err(|e| format!("VCI financials HTTP error: {e}"))?;

    if !resp.status().is_success() {
        return Err(format!("VCI financials returned HTTP {}", resp.status()));
    }

    let raw: Value = resp
        .json()
        .await
        .map_err(|e| format!("VCI financials JSON decode error: {e}"))?;

    let Some(data) = raw.get("data") else {
        return Ok(json!([]));
    };

    if report_type == "ratio" {
        return Ok(if data.is_array() { data.clone() } else { json!([]) });
    }

    let period_key = if period == "year" { "years" } else { "quarters" };
    Ok(data.get(period_key).cloned().unwrap_or_else(|| json!([])))
}

/// Fetch market breadth / index snapshot directly from DNSE OpenAPI using HMAC-SHA256.
pub async fn fetch_dnse_market_breadth(
    http: &reqwest::Client,
    index_code: String,
) -> Result<Value, String> {
    let api_key = std::env::var("DNSE_API_KEY").unwrap_or_default();
    let api_secret = std::env::var("DNSE_API_SECRET").unwrap_or_default();
    if api_key.trim().is_empty() || api_secret.trim().is_empty() {
        return Ok(json!({ "available": false, "reason": "DNSE credentials not configured" }));
    }

    let norm_code = match index_code.trim().to_lowercase().as_str() {
        "vnindex" | "hose" | "vni" => "VNINDEX".to_string(),
        "vn30" => "VN30".to_string(),
        "hnx" | "hnxindex" | "hnx-index" => "HNX".to_string(),
        "hnx30" => "HNX30".to_string(),
        "upcom" | "upcomindex" => "UPCOM".to_string(),
        other => other.to_uppercase(),
    };

    let now_vn = Utc::now().with_timezone(&Ho_Chi_Minh);
    let date_val = now_vn.format("%a, %d %b %Y %H:%M:%S GMT+7").to_string();
    let nonce = Uuid::new_v4().simple().to_string();
    let signing_str = format!(
        "(request-target): get /market-index\nx-aux-date: {date_val}\nnonce: {nonce}"
    );

    let mut mac = HmacSha256::new_from_slice(api_secret.as_bytes())
        .map_err(|_| "Invalid DNSE secret".to_string())?;
    mac.update(signing_str.as_bytes());
    let sig_b64 = B64.encode(mac.finalize().into_bytes());
    let sig_header = format!(
        r#"Signature keyId="{api_key}",algorithm="hmac-sha256",headers="(request-target) x-aux-date nonce",signature="{sig_b64}",nonce="{nonce}""#
    );

    let today = now_vn.date_naive();
    let t1 = (today - chrono::Duration::days(5))
        .and_hms_opt(8, 30, 0)
        .and_then(|dt| Ho_Chi_Minh.from_local_datetime(&dt).single())
        .map(|dt| dt.timestamp())
        .unwrap_or(0);
    let t2 = today
        .and_hms_opt(15, 30, 0)
        .and_then(|dt| Ho_Chi_Minh.from_local_datetime(&dt).single())
        .map(|dt| dt.timestamp())
        .unwrap_or_else(|| Utc::now().timestamp());

    let url = format!(
        "https://openapi.dnse.com.vn/market-index?indexName={norm_code}&fromDate={t1}&toDate={t2}&limit=200&order=DESC"
    );
    let resp = http
        .get(&url)
        .header("X-Aux-Date", &date_val)
        .header("X-Signature", &sig_header)
        .header("x-api-key", &api_key)
        .header("Accept", "application/json")
        .send()
        .await
        .map_err(|e| format!("DNSE market-index HTTP error: {e}"))?;

    if !resp.status().is_success() {
        return Ok(json!({
            "available": false,
            "index_code": norm_code,
            "status": resp.status().as_u16(),
        }));
    }

    let body: Value = resp.json().await.unwrap_or_else(|_| json!([]));
    let items = if body.is_array() {
        body
    } else {
        body.get("data").cloned().unwrap_or_else(|| json!([]))
    };
    let has_items = items.as_array().is_some_and(|a| !a.is_empty());

    Ok(json!({
        "available": has_items,
        "index_code": norm_code,
        "items": items,
    }))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_pure_rust_runtime_status() {
        let status = runtime_status();
        assert_eq!(status.get("available").and_then(|v| v.as_bool()), Some(true));
        assert_eq!(status.get("runtime").and_then(|v| v.as_str()), Some("pure-rust"));
        assert_eq!(
            status.get("python_required").and_then(|v| v.as_bool()),
            Some(false)
        );
    }
}
