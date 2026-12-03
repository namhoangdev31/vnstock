use axum::{
    body::Body,
    extract::State,
    http::{HeaderName, HeaderValue, Request, StatusCode},
    response::{IntoResponse, Response},
};

use crate::AppState;

pub async fn fallback_proxy(
    State(state): State<AppState>,
    req: Request<Body>,
) -> Response {
    let method = req.method().clone();
    let uri = req.uri();
    let path_and_query = uri
        .path_and_query()
        .map(|pq| pq.as_str())
        .unwrap_or(uri.path());
    let target_url = format!("{}{}", state.settings.upstream_url.trim_end_matches('/'), path_and_query);

    let mut out_headers = reqwest::header::HeaderMap::new();
    for (name, value) in req.headers() {
        if name.as_str().eq_ignore_ascii_case("host") {
            continue;
        }
        if let (Ok(r_name), Ok(r_val)) = (
            reqwest::header::HeaderName::from_bytes(name.as_str().as_bytes()),
            reqwest::header::HeaderValue::from_bytes(value.as_bytes()),
        ) {
            out_headers.insert(r_name, r_val);
        }
    }

    let body_bytes = match axum::body::to_bytes(req.into_body(), 32 * 1024 * 1024).await {
        Ok(b) => b,
        Err(err) => {
            return (
                StatusCode::BAD_REQUEST,
                format!("Failed to read request body: {err}"),
            )
                .into_response();
        }
    };

    let req_method = match reqwest::Method::from_bytes(method.as_str().as_bytes()) {
        Ok(m) => m,
        Err(err) => {
            return (
                StatusCode::BAD_REQUEST,
                format!("Invalid HTTP method: {err}"),
            )
                .into_response();
        }
    };

    let upstream_resp = match state
        .http
        .request(req_method, &target_url)
        .headers(out_headers)
        .body(body_bytes)
        .send()
        .await
    {
        Ok(r) => r,
        Err(err) => {
            return (
                StatusCode::BAD_GATEWAY,
                format!("Upstream FastAPI unavailable: {err}"),
            )
                .into_response();
        }
    };

    let status = StatusCode::from_u16(upstream_resp.status().as_u16())
        .unwrap_or(StatusCode::BAD_GATEWAY);
    let resp_headers = upstream_resp.headers().clone();
    let resp_bytes = match upstream_resp.bytes().await {
        Ok(b) => b,
        Err(err) => {
            return (
                StatusCode::BAD_GATEWAY,
                format!("Failed to read upstream body: {err}"),
            )
                .into_response();
        }
    };

    let mut response = Response::new(Body::from(resp_bytes));
    *response.status_mut() = status;
    for (name, value) in &resp_headers {
        if let (Ok(a_name), Ok(a_val)) = (
            HeaderName::from_bytes(name.as_str().as_bytes()),
            HeaderValue::from_bytes(value.as_bytes()),
        ) {
            response.headers_mut().insert(a_name, a_val);
        }
    }
    response.headers_mut().insert(
        HeaderName::from_static("x-served-by"),
        HeaderValue::from_static("fastapi-fallback"),
    );
    response
}
