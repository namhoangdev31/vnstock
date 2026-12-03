use axum::{
    extract::{Path, Query, State},
    http::StatusCode,
    response::IntoResponse,
    Json,
};
use chrono::{DateTime, Utc};
use serde::{Deserialize, Serialize};
use uuid::Uuid;

use crate::{auth::CurrentUser, AppState};

#[derive(Debug, Serialize, sqlx::FromRow)]
pub struct ItemRow {
    pub id: Uuid,
    pub title: String,
    pub description: Option<String>,
    pub created_at: Option<DateTime<Utc>>,
    pub owner_id: Uuid,
}

#[derive(Debug, Deserialize)]
pub struct Pagination {
    pub skip: Option<i64>,
    pub limit: Option<i64>,
}

#[derive(Debug, Deserialize)]
pub struct ItemCreate {
    pub title: String,
    pub description: Option<String>,
}

#[derive(Debug, Deserialize)]
pub struct ItemUpdate {
    pub title: Option<String>,
    pub description: Option<String>,
}

pub async fn read_items(
    State(state): State<AppState>,
    CurrentUser(user): CurrentUser,
    Query(q): Query<Pagination>,
) -> impl IntoResponse {
    let skip = q.skip.unwrap_or(0).max(0);
    let limit = q.limit.unwrap_or(100).clamp(1, 1000);

    let (count_res, items_res) = if user.is_superuser {
        let count = sqlx::query_scalar::<_, i64>(r#"SELECT COUNT(*) FROM item"#)
            .fetch_one(&state.db)
            .await;
        let items = sqlx::query_as::<_, ItemRow>(
            r#"SELECT id, title, description, created_at, owner_id FROM item ORDER BY created_at DESC OFFSET $1 LIMIT $2"#,
        )
        .bind(skip)
        .bind(limit)
        .fetch_all(&state.db)
        .await;
        (count, items)
    } else {
        let count = sqlx::query_scalar::<_, i64>(
            r#"SELECT COUNT(*) FROM item WHERE owner_id = $1"#,
        )
        .bind(user.id)
        .fetch_one(&state.db)
        .await;
        let items = sqlx::query_as::<_, ItemRow>(
            r#"SELECT id, title, description, created_at, owner_id FROM item WHERE owner_id = $1 ORDER BY created_at DESC OFFSET $2 LIMIT $3"#,
        )
        .bind(user.id)
        .bind(skip)
        .bind(limit)
        .fetch_all(&state.db)
        .await;
        (count, items)
    };

    match (count_res, items_res) {
        (Ok(count), Ok(data)) => (
            StatusCode::OK,
            Json(serde_json::json!({ "data": data, "count": count })),
        )
            .into_response(),
        (Err(e), _) | (_, Err(e)) => (
            StatusCode::INTERNAL_SERVER_ERROR,
            Json(serde_json::json!({ "detail": format!("Database error: {e}") })),
        )
            .into_response(),
    }
}

pub async fn read_item(
    State(state): State<AppState>,
    CurrentUser(user): CurrentUser,
    Path(id): Path<Uuid>,
) -> impl IntoResponse {
    let item = sqlx::query_as::<_, ItemRow>(
        r#"SELECT id, title, description, created_at, owner_id FROM item WHERE id = $1"#,
    )
    .bind(id)
    .fetch_optional(&state.db)
    .await;

    match item {
        Ok(Some(it)) => {
            if !user.is_superuser && it.owner_id != user.id {
                return (
                    StatusCode::FORBIDDEN,
                    Json(serde_json::json!({ "detail": "Not enough permissions" })),
                )
                    .into_response();
            }
            (StatusCode::OK, Json(it)).into_response()
        }
        Ok(None) => (
            StatusCode::NOT_FOUND,
            Json(serde_json::json!({ "detail": "Item not found" })),
        )
            .into_response(),
        Err(e) => (
            StatusCode::INTERNAL_SERVER_ERROR,
            Json(serde_json::json!({ "detail": format!("Database error: {e}") })),
        )
            .into_response(),
    }
}

pub async fn create_item(
    State(state): State<AppState>,
    CurrentUser(user): CurrentUser,
    Json(body): Json<ItemCreate>,
) -> impl IntoResponse {
    let id = Uuid::new_v4();
    let now = Utc::now();
    let res = sqlx::query_as::<_, ItemRow>(
        r#"INSERT INTO item (id, title, description, created_at, owner_id)
           VALUES ($1, $2, $3, $4, $5)
           RETURNING id, title, description, created_at, owner_id"#,
    )
    .bind(id)
    .bind(&body.title)
    .bind(&body.description)
    .bind(now)
    .bind(user.id)
    .fetch_one(&state.db)
    .await;

    match res {
        Ok(item) => (StatusCode::OK, Json(item)).into_response(),
        Err(e) => (
            StatusCode::INTERNAL_SERVER_ERROR,
            Json(serde_json::json!({ "detail": format!("Database error: {e}") })),
        )
            .into_response(),
    }
}

pub async fn update_item(
    State(state): State<AppState>,
    CurrentUser(user): CurrentUser,
    Path(id): Path<Uuid>,
    Json(body): Json<ItemUpdate>,
) -> impl IntoResponse {
    let existing = sqlx::query_as::<_, ItemRow>(
        r#"SELECT id, title, description, created_at, owner_id FROM item WHERE id = $1"#,
    )
    .bind(id)
    .fetch_optional(&state.db)
    .await;

    let item = match existing {
        Ok(Some(it)) => it,
        Ok(None) => {
            return (
                StatusCode::NOT_FOUND,
                Json(serde_json::json!({ "detail": "Item not found" })),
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

    if !user.is_superuser && item.owner_id != user.id {
        return (
            StatusCode::FORBIDDEN,
            Json(serde_json::json!({ "detail": "Not enough permissions" })),
        )
            .into_response();
    }

    let new_title = body.title.unwrap_or(item.title);
    let new_desc = body.description.or(item.description);

    let updated = sqlx::query_as::<_, ItemRow>(
        r#"UPDATE item SET title = $1, description = $2 WHERE id = $3
           RETURNING id, title, description, created_at, owner_id"#,
    )
    .bind(new_title)
    .bind(new_desc)
    .bind(id)
    .fetch_one(&state.db)
    .await;

    match updated {
        Ok(it) => (StatusCode::OK, Json(it)).into_response(),
        Err(e) => (
            StatusCode::INTERNAL_SERVER_ERROR,
            Json(serde_json::json!({ "detail": format!("Database error: {e}") })),
        )
            .into_response(),
    }
}

pub async fn delete_item(
    State(state): State<AppState>,
    CurrentUser(user): CurrentUser,
    Path(id): Path<Uuid>,
) -> impl IntoResponse {
    let existing = sqlx::query_as::<_, ItemRow>(
        r#"SELECT id, title, description, created_at, owner_id FROM item WHERE id = $1"#,
    )
    .bind(id)
    .fetch_optional(&state.db)
    .await;

    let item = match existing {
        Ok(Some(it)) => it,
        Ok(None) => {
            return (
                StatusCode::NOT_FOUND,
                Json(serde_json::json!({ "detail": "Item not found" })),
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

    if !user.is_superuser && item.owner_id != user.id {
        return (
            StatusCode::FORBIDDEN,
            Json(serde_json::json!({ "detail": "Not enough permissions" })),
        )
            .into_response();
    }

    match sqlx::query(r#"DELETE FROM item WHERE id = $1"#)
        .bind(id)
        .execute(&state.db)
        .await
    {
        Ok(_) => (
            StatusCode::OK,
            Json(serde_json::json!({ "message": "Item deleted successfully" })),
        )
            .into_response(),
        Err(e) => (
            StatusCode::INTERNAL_SERVER_ERROR,
            Json(serde_json::json!({ "detail": format!("Database error: {e}") })),
        )
            .into_response(),
    }
}
