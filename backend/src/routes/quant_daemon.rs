use axum::{
    extract::{Query, State},
    http::StatusCode,
    Json,
};
use chrono::{DateTime, Utc};
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};

use crate::{
    auth::CurrentUser,
    domain::indicators,
    AppState,
};

#[derive(Debug, Clone, Serialize, Default)]
pub struct DaemonRuntimeState {
    pub running: bool,
    pub paused: bool,
    pub cycles_completed: u64,
    pub last_cycle_at: Option<DateTime<Utc>>,
    pub last_error: Option<String>,
}

#[derive(Debug, Deserialize)]
pub struct StartDaemonQuery {
    pub force: Option<bool>,
}

fn require_superuser(user: &CurrentUser) -> Result<(), (StatusCode, Json<Value>)> {
    if !user.0.is_superuser {
        return Err((
            StatusCode::FORBIDDEN,
            Json(json!({ "detail": "Not enough privileges" })),
        ));
    }
    Ok(())
}

async fn status_payload(state: &AppState) -> Value {
    let guard = state.daemon.read().await;
    json!({
        "running": guard.running,
        "paused": guard.paused,
        "phase": indicators::vn_session_phase(),
        "cycles_completed": guard.cycles_completed,
        "last_cycle_at": guard.last_cycle_at,
        "last_error": guard.last_error,
        "runtime": "rust-tokio",
    })
}

pub async fn get_daemon_status(
    State(state): State<AppState>,
    user: CurrentUser,
) -> Result<Json<Value>, (StatusCode, Json<Value>)> {
    require_superuser(&user)?;
    Ok(Json(status_payload(&state).await))
}

pub async fn pause_daemon(
    State(state): State<AppState>,
    user: CurrentUser,
) -> Result<Json<Value>, (StatusCode, Json<Value>)> {
    require_superuser(&user)?;
    state.daemon.write().await.paused = true;
    Ok(Json(status_payload(&state).await))
}

pub async fn resume_daemon(
    State(state): State<AppState>,
    user: CurrentUser,
) -> Result<Json<Value>, (StatusCode, Json<Value>)> {
    require_superuser(&user)?;
    {
        let mut guard = state.daemon.write().await;
        guard.paused = false;
        guard.last_error = None;
    }
    Ok(Json(status_payload(&state).await))
}

pub async fn trigger_daemon_cycle(
    State(state): State<AppState>,
    user: CurrentUser,
) -> Result<Json<Value>, (StatusCode, Json<Value>)> {
    require_superuser(&user)?;
    let now = Utc::now();
    let phase = indicators::vn_session_phase();
    let log_res = sqlx::query(
        r#"
        INSERT INTO daemon_session_log (id, session_phase, status, metadata_info, created_at)
        VALUES ($1, $2, 'completed', $3, $4)
        "#,
    )
    .bind(uuid::Uuid::new_v4())
    .bind(phase)
    .bind(json!({ "trigger": "manual", "runtime": "rust-tokio" }))
    .bind(now)
    .execute(&state.db)
    .await;

    {
        let mut guard = state.daemon.write().await;
        guard.cycles_completed += 1;
        guard.last_cycle_at = Some(now);
        if let Err(err) = log_res {
            guard.last_error = Some(err.to_string());
        } else {
            guard.last_error = None;
        }
    }

    Ok(Json(status_payload(&state).await))
}

pub async fn start_daemon(
    State(state): State<AppState>,
    user: CurrentUser,
    Query(q): Query<StartDaemonQuery>,
) -> Result<Json<Value>, (StatusCode, Json<Value>)> {
    require_superuser(&user)?;
    {
        let mut guard = state.daemon.write().await;
        guard.running = true;
        if q.force.unwrap_or(false) {
            guard.paused = false;
        }
    }
    Ok(Json(status_payload(&state).await))
}

pub async fn stop_daemon(
    State(state): State<AppState>,
    user: CurrentUser,
) -> Result<Json<Value>, (StatusCode, Json<Value>)> {
    require_superuser(&user)?;
    state.daemon.write().await.running = false;
    Ok(Json(status_payload(&state).await))
}

pub async fn break_daemon_lease(
    State(state): State<AppState>,
    user: CurrentUser,
) -> Result<Json<Value>, (StatusCode, Json<Value>)> {
    require_superuser(&user)?;
    let broken = sqlx::query("SELECT pg_advisory_unlock_all()")
        .execute(&state.db)
        .await
        .is_ok();
    Ok(Json(json!({
        "lease_broken": broken,
        "status": status_payload(&state).await,
    })))
}
