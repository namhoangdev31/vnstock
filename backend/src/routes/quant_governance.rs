use axum::{
    extract::{Path, State},
    http::StatusCode,
    Json,
};
use chrono::Utc;
use serde_json::{json, Value};
use sqlx::Row;
use uuid::Uuid;

use crate::{auth::CurrentUser, AppState};

const BASELINE_W1: f64 = 0.33;
const BASELINE_W2: f64 = 0.33;
const BASELINE_W3: f64 = 0.34;
const MIN_WEIGHT: f64 = 0.15;
const MAX_WEIGHT: f64 = 0.60;
const MAX_DELTA: f64 = 0.05;

fn project_weights(proposal: [f64; 3], active: [f64; 3]) -> [f64; 3] {
    let lower = [
        (active[0] - MAX_DELTA).max(MIN_WEIGHT),
        (active[1] - MAX_DELTA).max(MIN_WEIGHT),
        (active[2] - MAX_DELTA).max(MIN_WEIGHT),
    ];
    let upper = [
        (active[0] + MAX_DELTA).min(MAX_WEIGHT),
        (active[1] + MAX_DELTA).min(MAX_WEIGHT),
        (active[2] + MAX_DELTA).min(MAX_WEIGHT),
    ];
    let mut vals = [
        proposal[0].clamp(lower[0], upper[0]),
        proposal[1].clamp(lower[1], upper[1]),
        proposal[2].clamp(lower[2], upper[2]),
    ];
    for _ in 0..8 {
        let residual = 1.0 - (vals[0] + vals[1] + vals[2]);
        if residual.abs() < 1e-10 {
            break;
        }
        let mut candidates = Vec::new();
        for i in 0..3 {
            if vals[i] > lower[i] + 1e-10 && vals[i] < upper[i] - 1e-10 {
                candidates.push(i);
            }
        }
        if candidates.is_empty() {
            for i in 0..3 {
                if (residual > 0.0 && vals[i] < upper[i])
                    || (residual < 0.0 && vals[i] > lower[i])
                {
                    candidates.push(i);
                }
            }
        }
        if candidates.is_empty() {
            break;
        }
        let share = residual / (candidates.len() as f64);
        for i in candidates {
            vals[i] = (vals[i] + share).clamp(lower[i], upper[i]);
        }
    }
    [
        (vals[0] * 1e8).round() / 1e8,
        (vals[1] * 1e8).round() / 1e8,
        (vals[2] * 1e8).round() / 1e8,
    ]
}

fn version_row_to_json(r: &sqlx::postgres::PgRow) -> Value {
    json!({
        "id": r.get::<Uuid, _>("id"),
        "version_tag": r.get::<String, _>("version_tag"),
        "w1": r.get::<f64, _>("w1"),
        "w2": r.get::<f64, _>("w2"),
        "w3": r.get::<f64, _>("w3"),
        "parameter_snapshot": r.get::<Value, _>("parameter_snapshot"),
        "is_active": r.get::<bool, _>("is_active"),
        "auto_promoted": r.get::<bool, _>("auto_promoted"),
        "auto_promotion_enabled": r.get::<bool, _>("auto_promotion_enabled"),
        "circuit_breaker_tripped": r.get::<bool, _>("circuit_breaker_tripped"),
        "promoted_at": r.get::<Option<chrono::DateTime<Utc>>, _>("promoted_at"),
        "rolled_back_at": r.get::<Option<chrono::DateTime<Utc>>, _>("rolled_back_at"),
        "rollback_reason": r.get::<Option<String>, _>("rollback_reason"),
        "created_at": r.get::<chrono::DateTime<Utc>, _>("created_at"),
    })
}

pub async fn list_versions(
    State(state): State<AppState>,
    CurrentUser(user): CurrentUser,
) -> Result<Json<Vec<Value>>, (StatusCode, Json<Value>)> {
    if !user.is_active {
        return Err((
            StatusCode::FORBIDDEN,
            Json(json!({ "detail": "Inactive user" })),
        ));
    }
    let rows = sqlx::query(
        r#"
        SELECT id, version_tag, w1::float8 AS w1, w2::float8 AS w2, w3::float8 AS w3,
               parameter_snapshot, is_active, auto_promoted, auto_promotion_enabled,
               circuit_breaker_tripped, promoted_at, rolled_back_at, rollback_reason, created_at
        FROM model_version_snapshot
        ORDER BY created_at DESC
        "#,
    )
    .fetch_all(&state.db)
    .await
    .map_err(|e| {
        (
            StatusCode::INTERNAL_SERVER_ERROR,
            Json(json!({ "detail": e.to_string() })),
        )
    })?;

    Ok(Json(rows.iter().map(version_row_to_json).collect()))
}

pub async fn auto_recalibrate(
    State(state): State<AppState>,
    CurrentUser(user): CurrentUser,
) -> Result<Json<Value>, (StatusCode, Json<Value>)> {
    if !user.is_superuser {
        return Err((
            StatusCode::FORBIDDEN,
            Json(json!({ "detail": "Not enough privileges" })),
        ));
    }

    let active_row = sqlx::query(
        r#"
        SELECT id, version_tag, w1::float8 AS w1, w2::float8 AS w2, w3::float8 AS w3,
               auto_promotion_enabled, circuit_breaker_tripped
        FROM model_version_snapshot
        WHERE is_active = true
        ORDER BY created_at DESC
        LIMIT 1
        "#,
    )
    .fetch_optional(&state.db)
    .await
    .map_err(|e| {
        (
            StatusCode::INTERNAL_SERVER_ERROR,
            Json(json!({ "detail": e.to_string() })),
        )
    })?;

    let active_weights = active_row
        .as_ref()
        .map(|r| {
            [
                r.get::<f64, _>("w1"),
                r.get::<f64, _>("w2"),
                r.get::<f64, _>("w3"),
            ]
        })
        .unwrap_or([BASELINE_W1, BASELINE_W2, BASELINE_W3]);

    let breaker_tripped = active_row
        .as_ref()
        .map(|r| r.get::<bool, _>("circuit_breaker_tripped"))
        .unwrap_or(false);

    if breaker_tripped {
        return Ok(Json(json!({
            "promoted": false,
            "reason": "circuit breaker is tripped; manual reset required",
            "active_weights": { "w1": active_weights[0], "w2": active_weights[1], "w3": active_weights[2] },
        })));
    }

    let scored_rows = sqlx::query(
        r#"
        SELECT directional_correct, brier_score::float8 AS brier_score
        FROM forecast_journal
        WHERE status = 'scored'
          AND predicted_at >= NOW() - INTERVAL '30 days'
        ORDER BY predicted_at DESC
        LIMIT 200
        "#,
    )
    .fetch_all(&state.db)
    .await
    .unwrap_or_default();

    let count = scored_rows.len();
    if count < 5 {
        return Ok(Json(json!({
            "promoted": false,
            "reason": format!("insufficient scored samples ({count} < 5)"),
            "sample_count": count,
            "active_weights": { "w1": active_weights[0], "w2": active_weights[1], "w3": active_weights[2] },
        })));
    }

    // Check 3 consecutive directional misses for circuit breaker
    let recent3_missed = scored_rows
        .iter()
        .take(3)
        .filter_map(|r| r.get::<Option<i32>, _>("directional_correct"))
        .filter(|d| *d == 0)
        .count();

    if recent3_missed == 3 {
        let now = Utc::now();
        let tag = format!("defensive-breaker-{}", now.format("%Y%m%d%H%M%S"));
        let _ = sqlx::query("UPDATE model_version_snapshot SET is_active = false, updated_at = $1 WHERE is_active = true")
            .bind(now)
            .execute(&state.db)
            .await;
        let _ = sqlx::query(
            r#"
            INSERT INTO model_version_snapshot (
                id, version_tag, w1, w2, w3, parameter_snapshot,
                is_active, auto_promoted, auto_promotion_enabled, circuit_breaker_tripped,
                promoted_at, created_at, updated_at
            ) VALUES ($1, $2, $3, $4, $5, $6, true, true, false, true, $7, $7, $7)
            "#,
        )
        .bind(Uuid::new_v4())
        .bind(&tag)
        .bind(BASELINE_W1)
        .bind(BASELINE_W2)
        .bind(BASELINE_W3)
        .bind(json!({ "source": "auto-circuit-breaker", "recent_misses": 3 }))
        .bind(now)
        .execute(&state.db)
        .await;

        return Ok(Json(json!({
            "promoted": false,
            "circuit_breaker_tripped": true,
            "version_tag": tag,
            "reason": "3 consecutive directional misses; reverted to baseline weights",
            "active_weights": { "w1": BASELINE_W1, "w2": BASELINE_W2, "w3": BASELINE_W3 },
        })));
    }

    let da_sum: f64 = scored_rows
        .iter()
        .filter_map(|r| r.get::<Option<i32>, _>("directional_correct"))
        .map(|v| v as f64)
        .sum();
    let da = da_sum / (count as f64);

    let proposal = project_weights(
        [
            active_weights[0] + (da - 0.5) * 0.04,
            active_weights[1],
            active_weights[2] - (da - 0.5) * 0.04,
        ],
        active_weights,
    );
    let now = Utc::now();
    let tag = format!("auto-{}", now.format("%Y%m%d%H%M%S"));
    let _ = sqlx::query("UPDATE model_version_snapshot SET is_active = false, updated_at = $1 WHERE is_active = true")
        .bind(now)
        .execute(&state.db)
        .await;

    sqlx::query(
        r#"
        INSERT INTO model_version_snapshot (
            id, version_tag, w1, w2, w3, parameter_snapshot,
            is_active, auto_promoted, auto_promotion_enabled, circuit_breaker_tripped,
            promoted_at, created_at, updated_at
        ) VALUES ($1, $2, $3, $4, $5, $6, true, true, true, false, $7, $7, $7)
        "#,
    )
    .bind(Uuid::new_v4())
    .bind(&tag)
    .bind(proposal[0])
    .bind(proposal[1])
    .bind(proposal[2])
    .bind(json!({ "source": "walk-forward-gate", "sample_count": count, "directional_accuracy": da }))
    .bind(now)
    .execute(&state.db)
    .await
    .map_err(|e| {
        (
            StatusCode::INTERNAL_SERVER_ERROR,
            Json(json!({ "detail": e.to_string() })),
        )
    })?;

    Ok(Json(json!({
        "promoted": true,
        "version_tag": tag,
        "sample_count": count,
        "directional_accuracy": da,
        "active_weights": { "w1": proposal[0], "w2": proposal[1], "w3": proposal[2] },
    })))
}

pub async fn rollback_version(
    State(state): State<AppState>,
    CurrentUser(user): CurrentUser,
    Path(version_tag): Path<String>,
) -> Result<Json<Value>, (StatusCode, Json<Value>)> {
    if !user.is_superuser {
        return Err((
            StatusCode::FORBIDDEN,
            Json(json!({ "detail": "Not enough privileges" })),
        ));
    }
    let now = Utc::now();
    let target = sqlx::query(
        "SELECT id FROM model_version_snapshot WHERE version_tag = $1",
    )
    .bind(&version_tag)
    .fetch_optional(&state.db)
    .await
    .map_err(|e| {
        (
            StatusCode::INTERNAL_SERVER_ERROR,
            Json(json!({ "detail": e.to_string() })),
        )
    })?;

    let Some(target_row) = target else {
        return Err((
            StatusCode::NOT_FOUND,
            Json(json!({ "detail": "Model version not found" })),
        ));
    };
    let target_id: Uuid = target_row.get("id");

    let _ = sqlx::query("UPDATE model_version_snapshot SET is_active = false, updated_at = $1 WHERE is_active = true AND id <> $2")
        .bind(now)
        .bind(target_id)
        .execute(&state.db)
        .await;

    let updated = sqlx::query(
        r#"
        UPDATE model_version_snapshot
        SET is_active = true, auto_promotion_enabled = true,
            rolled_back_at = $1, rollback_reason = 'manual rollback', updated_at = $1
        WHERE id = $2
        RETURNING id, version_tag, w1::float8 AS w1, w2::float8 AS w2, w3::float8 AS w3,
                  parameter_snapshot, is_active, auto_promoted, auto_promotion_enabled,
                  circuit_breaker_tripped, promoted_at, rolled_back_at, rollback_reason, created_at
        "#,
    )
    .bind(now)
    .bind(target_id)
    .fetch_one(&state.db)
    .await
    .map_err(|e| {
        (
            StatusCode::INTERNAL_SERVER_ERROR,
            Json(json!({ "detail": e.to_string() })),
        )
    })?;

    Ok(Json(version_row_to_json(&updated)))
}

pub async fn reset_circuit_breaker(
    State(state): State<AppState>,
    CurrentUser(user): CurrentUser,
) -> Result<Json<Value>, (StatusCode, Json<Value>)> {
    if !user.is_superuser {
        return Err((
            StatusCode::FORBIDDEN,
            Json(json!({ "detail": "Not enough privileges" })),
        ));
    }
    let now = Utc::now();
    let _ = sqlx::query("UPDATE model_version_snapshot SET is_active = false, updated_at = $1 WHERE is_active = true")
        .bind(now)
        .execute(&state.db)
        .await;

    let tag = format!("defensive-{}", now.format("%Y%m%d%H%M%S"));
    let row = sqlx::query(
        r#"
        INSERT INTO model_version_snapshot (
            id, version_tag, w1, w2, w3, parameter_snapshot,
            is_active, auto_promoted, auto_promotion_enabled, circuit_breaker_tripped,
            promoted_at, created_at, updated_at
        ) VALUES ($1, $2, $3, $4, $5, $6, true, false, true, false, $7, $7, $7)
        RETURNING id, version_tag, w1::float8 AS w1, w2::float8 AS w2, w3::float8 AS w3,
                  parameter_snapshot, is_active, auto_promoted, auto_promotion_enabled,
                  circuit_breaker_tripped, promoted_at, rolled_back_at, rollback_reason, created_at
        "#,
    )
    .bind(Uuid::new_v4())
    .bind(&tag)
    .bind(BASELINE_W1)
    .bind(BASELINE_W2)
    .bind(BASELINE_W3)
    .bind(json!({ "source": "manual-breaker-reset" }))
    .bind(now)
    .fetch_one(&state.db)
    .await
    .map_err(|e| {
        (
            StatusCode::INTERNAL_SERVER_ERROR,
            Json(json!({ "detail": e.to_string() })),
        )
    })?;

    Ok(Json(version_row_to_json(&row)))
}
