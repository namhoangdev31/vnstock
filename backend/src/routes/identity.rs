use axum::{
    extract::{Form, Path, Query, State},
    http::StatusCode,
    response::IntoResponse,
    Json,
};
use chrono::Utc;
use serde::{Deserialize, Serialize};
use uuid::Uuid;

use crate::{
    auth::{
        create_access_token, hash_password, verify_and_update_password, verify_dummy_password,
        CurrentUser, UserRow,
    },
    AppState,
};

#[derive(Debug, Deserialize)]
pub struct OAuth2LoginForm {
    pub username: String,
    pub password: String,
}

#[derive(Debug, Serialize)]
pub struct TokenResponse {
    pub access_token: String,
    pub token_type: &'static str,
}

#[derive(Debug, Deserialize)]
pub struct Pagination {
    pub skip: Option<i64>,
    pub limit: Option<i64>,
}

#[derive(Debug, Deserialize)]
pub struct UserCreate {
    pub email: String,
    pub password: String,
    #[serde(default = "default_true")]
    pub is_active: bool,
    #[serde(default)]
    pub is_superuser: bool,
    pub full_name: Option<String>,
}

fn default_true() -> bool {
    true
}

#[derive(Debug, Deserialize)]
pub struct UserUpdateMe {
    pub full_name: Option<String>,
    pub email: Option<String>,
}

#[derive(Debug, Deserialize)]
pub struct UserUpdate {
    pub email: Option<String>,
    pub password: Option<String>,
    pub full_name: Option<String>,
    pub is_active: Option<bool>,
    pub is_superuser: Option<bool>,
}

#[derive(Debug, Deserialize)]
pub struct UpdatePassword {
    pub current_password: String,
    pub new_password: String,
}

fn require_superuser(user: &UserRow) -> Option<axum::response::Response> {
    if !user.is_superuser {
        Some(
            (
                StatusCode::FORBIDDEN,
                Json(serde_json::json!({ "detail": "The user doesn't have enough privileges" })),
            )
                .into_response(),
        )
    } else {
        None
    }
}

pub async fn login_access_token(
    State(state): State<AppState>,
    Form(form): Form<OAuth2LoginForm>,
) -> impl IntoResponse {
    let user = sqlx::query_as::<_, UserRow>(
        r#"SELECT id, email, is_active, is_superuser, full_name, hashed_password, created_at
           FROM "user" WHERE email = $1"#,
    )
    .bind(&form.username)
    .fetch_optional(&state.db)
    .await;

    let user = match user {
        Ok(Some(u)) => u,
        Ok(None) => {
            let pwd = form.password.clone();
            let _ = tokio::task::spawn_blocking(move || verify_dummy_password(&pwd)).await;
            return (
                StatusCode::BAD_REQUEST,
                Json(serde_json::json!({ "detail": "Incorrect email or password" })),
            )
                .into_response();
        }
        Err(err) => {
            return (
                StatusCode::INTERNAL_SERVER_ERROR,
                Json(serde_json::json!({ "detail": format!("Database error: {err}") })),
            )
                .into_response();
        }
    };

    let pwd = form.password.clone();
    let hashed = user.hashed_password.clone();
    let (verified, updated_hash) =
        match tokio::task::spawn_blocking(move || verify_and_update_password(&pwd, &hashed)).await {
            Ok(res) => res,
            Err(_) => {
                return (
                    StatusCode::INTERNAL_SERVER_ERROR,
                    Json(serde_json::json!({ "detail": "Password verification failed" })),
                )
                    .into_response();
            }
        };

    if !verified {
        return (
            StatusCode::BAD_REQUEST,
            Json(serde_json::json!({ "detail": "Incorrect email or password" })),
        )
            .into_response();
    }

    if let Some(new_hash) = updated_hash {
        let _ = sqlx::query(r#"UPDATE "user" SET hashed_password = $1 WHERE id = $2"#)
            .bind(new_hash)
            .bind(user.id)
            .execute(&state.db)
            .await;
    }

    if !user.is_active {
        return (
            StatusCode::BAD_REQUEST,
            Json(serde_json::json!({ "detail": "Inactive user" })),
        )
            .into_response();
    }

    match create_access_token(
        user.id,
        &state.settings.secret_key,
        state.settings.access_token_expire_minutes,
    ) {
        Ok(token) => (
            StatusCode::OK,
            Json(TokenResponse {
                access_token: token,
                token_type: "bearer",
            }),
        )
            .into_response(),
        Err(err) => (
            StatusCode::INTERNAL_SERVER_ERROR,
            Json(serde_json::json!({ "detail": format!("Token generation error: {err}") })),
        )
            .into_response(),
    }
}

pub async fn test_token(CurrentUser(user): CurrentUser) -> impl IntoResponse {
    (StatusCode::OK, Json(user))
}

pub async fn read_user_me(CurrentUser(user): CurrentUser) -> impl IntoResponse {
    (StatusCode::OK, Json(user))
}

pub async fn read_users(
    State(state): State<AppState>,
    CurrentUser(current_user): CurrentUser,
    Query(q): Query<Pagination>,
) -> impl IntoResponse {
    if let Some(err_resp) = require_superuser(&current_user) {
        return err_resp;
    }
    let skip = q.skip.unwrap_or(0).max(0);
    let limit = q.limit.unwrap_or(100).clamp(1, 1000);

    let count = sqlx::query_scalar::<_, i64>(r#"SELECT COUNT(*) FROM "user""#)
        .fetch_one(&state.db)
        .await;
    let users = sqlx::query_as::<_, UserRow>(
        r#"SELECT id, email, is_active, is_superuser, full_name, hashed_password, created_at
           FROM "user" ORDER BY created_at DESC OFFSET $1 LIMIT $2"#,
    )
    .bind(skip)
    .bind(limit)
    .fetch_all(&state.db)
    .await;

    match (count, users) {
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

pub async fn create_user(
    State(state): State<AppState>,
    CurrentUser(current_user): CurrentUser,
    Json(body): Json<UserCreate>,
) -> impl IntoResponse {
    if let Some(err_resp) = require_superuser(&current_user) {
        return err_resp;
    }

    let existing = sqlx::query_scalar::<_, Uuid>(r#"SELECT id FROM "user" WHERE email = $1"#)
        .bind(&body.email)
        .fetch_optional(&state.db)
        .await;

    match existing {
        Ok(Some(_)) => {
            return (
                StatusCode::BAD_REQUEST,
                Json(serde_json::json!({ "detail": "The user with this email already exists in the system." })),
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
        Ok(None) => {}
    }

    let pwd = body.password.clone();
    let hashed = match tokio::task::spawn_blocking(move || hash_password(&pwd)).await {
        Ok(Ok(h)) => h,
        _ => {
            return (
                StatusCode::INTERNAL_SERVER_ERROR,
                Json(serde_json::json!({ "detail": "Password hashing failed" })),
            )
                .into_response();
        }
    };

    let id = Uuid::new_v4();
    let now = Utc::now();
    let res = sqlx::query_as::<_, UserRow>(
        r#"INSERT INTO "user" (id, email, is_active, is_superuser, full_name, hashed_password, created_at)
           VALUES ($1, $2, $3, $4, $5, $6, $7)
           RETURNING id, email, is_active, is_superuser, full_name, hashed_password, created_at"#,
    )
    .bind(id)
    .bind(&body.email)
    .bind(body.is_active)
    .bind(body.is_superuser)
    .bind(&body.full_name)
    .bind(hashed)
    .bind(now)
    .fetch_one(&state.db)
    .await;

    match res {
        Ok(u) => (StatusCode::OK, Json(u)).into_response(),
        Err(e) => (
            StatusCode::INTERNAL_SERVER_ERROR,
            Json(serde_json::json!({ "detail": format!("Database error: {e}") })),
        )
            .into_response(),
    }
}

pub async fn update_user_me(
    State(state): State<AppState>,
    CurrentUser(current_user): CurrentUser,
    Json(body): Json<UserUpdateMe>,
) -> impl IntoResponse {
    if let Some(ref email) = body.email {
        let existing = sqlx::query_scalar::<_, Uuid>(r#"SELECT id FROM "user" WHERE email = $1"#)
            .bind(email)
            .fetch_optional(&state.db)
            .await;
        if let Ok(Some(eid)) = existing
            && eid != current_user.id
        {
            return (
                StatusCode::CONFLICT,
                Json(serde_json::json!({ "detail": "User with this email already exists" })),
            )
                .into_response();
        }
    }

    let new_email = body.email.unwrap_or(current_user.email);
    let new_name = body.full_name.or(current_user.full_name);

    let res = sqlx::query_as::<_, UserRow>(
        r#"UPDATE "user" SET email = $1, full_name = $2 WHERE id = $3
           RETURNING id, email, is_active, is_superuser, full_name, hashed_password, created_at"#,
    )
    .bind(new_email)
    .bind(new_name)
    .bind(current_user.id)
    .fetch_one(&state.db)
    .await;

    match res {
        Ok(u) => (StatusCode::OK, Json(u)).into_response(),
        Err(e) => (
            StatusCode::INTERNAL_SERVER_ERROR,
            Json(serde_json::json!({ "detail": format!("Database error: {e}") })),
        )
            .into_response(),
    }
}

pub async fn update_password_me(
    State(state): State<AppState>,
    CurrentUser(current_user): CurrentUser,
    Json(body): Json<UpdatePassword>,
) -> impl IntoResponse {
    let cur = body.current_password.clone();
    let hashed = current_user.hashed_password.clone();
    let verified = tokio::task::spawn_blocking(move || verify_and_update_password(&cur, &hashed).0)
        .await
        .unwrap_or_default();

    if !verified {
        return (
            StatusCode::BAD_REQUEST,
            Json(serde_json::json!({ "detail": "Incorrect password" })),
        )
            .into_response();
    }
    if body.current_password == body.new_password {
        return (
            StatusCode::BAD_REQUEST,
            Json(serde_json::json!({ "detail": "New password cannot be the same as the current one" })),
        )
            .into_response();
    }

    let new_pwd = body.new_password.clone();
    let new_hash = match tokio::task::spawn_blocking(move || hash_password(&new_pwd)).await {
        Ok(Ok(h)) => h,
        _ => {
            return (
                StatusCode::INTERNAL_SERVER_ERROR,
                Json(serde_json::json!({ "detail": "Password hashing failed" })),
            )
                .into_response();
        }
    };

    match sqlx::query(r#"UPDATE "user" SET hashed_password = $1 WHERE id = $2"#)
        .bind(new_hash)
        .bind(current_user.id)
        .execute(&state.db)
        .await
    {
        Ok(_) => (
            StatusCode::OK,
            Json(serde_json::json!({ "message": "Password updated successfully" })),
        )
            .into_response(),
        Err(e) => (
            StatusCode::INTERNAL_SERVER_ERROR,
            Json(serde_json::json!({ "detail": format!("Database error: {e}") })),
        )
            .into_response(),
    }
}

pub async fn delete_user_me(
    State(state): State<AppState>,
    CurrentUser(current_user): CurrentUser,
) -> impl IntoResponse {
    if current_user.is_superuser {
        return (
            StatusCode::FORBIDDEN,
            Json(serde_json::json!({ "detail": "Super users are not allowed to delete themselves" })),
        )
            .into_response();
    }
    match sqlx::query(r#"DELETE FROM "user" WHERE id = $1"#)
        .bind(current_user.id)
        .execute(&state.db)
        .await
    {
        Ok(_) => (
            StatusCode::OK,
            Json(serde_json::json!({ "message": "User deleted successfully" })),
        )
            .into_response(),
        Err(e) => (
            StatusCode::INTERNAL_SERVER_ERROR,
            Json(serde_json::json!({ "detail": format!("Database error: {e}") })),
        )
            .into_response(),
    }
}

pub async fn read_user_by_id(
    State(state): State<AppState>,
    CurrentUser(current_user): CurrentUser,
    Path(user_id): Path<Uuid>,
) -> impl IntoResponse {
    if user_id == current_user.id {
        return (StatusCode::OK, Json(current_user)).into_response();
    }
    if let Some(err_resp) = require_superuser(&current_user) {
        return err_resp;
    }

    match sqlx::query_as::<_, UserRow>(
        r#"SELECT id, email, is_active, is_superuser, full_name, hashed_password, created_at
           FROM "user" WHERE id = $1"#,
    )
    .bind(user_id)
    .fetch_optional(&state.db)
    .await
    {
        Ok(Some(u)) => (StatusCode::OK, Json(u)).into_response(),
        Ok(None) => (
            StatusCode::NOT_FOUND,
            Json(serde_json::json!({ "detail": "User not found" })),
        )
            .into_response(),
        Err(e) => (
            StatusCode::INTERNAL_SERVER_ERROR,
            Json(serde_json::json!({ "detail": format!("Database error: {e}") })),
        )
            .into_response(),
    }
}

pub async fn update_user(
    State(state): State<AppState>,
    CurrentUser(current_user): CurrentUser,
    Path(user_id): Path<Uuid>,
    Json(body): Json<UserUpdate>,
) -> impl IntoResponse {
    if let Some(err_resp) = require_superuser(&current_user) {
        return err_resp;
    }

    let db_user = match sqlx::query_as::<_, UserRow>(
        r#"SELECT id, email, is_active, is_superuser, full_name, hashed_password, created_at
           FROM "user" WHERE id = $1"#,
    )
    .bind(user_id)
    .fetch_optional(&state.db)
    .await
    {
        Ok(Some(u)) => u,
        Ok(None) => {
            return (
                StatusCode::NOT_FOUND,
                Json(serde_json::json!({ "detail": "The user with this id does not exist in the system" })),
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

    if let Some(ref email) = body.email {
        let existing = sqlx::query_scalar::<_, Uuid>(r#"SELECT id FROM "user" WHERE email = $1"#)
            .bind(email)
            .fetch_optional(&state.db)
            .await;
        if let Ok(Some(eid)) = existing
            && eid != user_id
        {
            return (
                StatusCode::CONFLICT,
                Json(serde_json::json!({ "detail": "User with this email already exists" })),
            )
                .into_response();
        }
    }

    let new_hash = if let Some(pwd) = body.password {
        match tokio::task::spawn_blocking(move || hash_password(&pwd)).await {
            Ok(Ok(h)) => h,
            _ => {
                return (
                    StatusCode::INTERNAL_SERVER_ERROR,
                    Json(serde_json::json!({ "detail": "Password hashing failed" })),
                )
                    .into_response();
            }
        }
    } else {
        db_user.hashed_password
    };

    let res = sqlx::query_as::<_, UserRow>(
        r#"UPDATE "user"
           SET email = $1, full_name = $2, is_active = $3, is_superuser = $4, hashed_password = $5
           WHERE id = $6
           RETURNING id, email, is_active, is_superuser, full_name, hashed_password, created_at"#,
    )
    .bind(body.email.unwrap_or(db_user.email))
    .bind(body.full_name.or(db_user.full_name))
    .bind(body.is_active.unwrap_or(db_user.is_active))
    .bind(body.is_superuser.unwrap_or(db_user.is_superuser))
    .bind(new_hash)
    .bind(user_id)
    .fetch_one(&state.db)
    .await;

    match res {
        Ok(u) => (StatusCode::OK, Json(u)).into_response(),
        Err(e) => (
            StatusCode::INTERNAL_SERVER_ERROR,
            Json(serde_json::json!({ "detail": format!("Database error: {e}") })),
        )
            .into_response(),
    }
}

pub async fn delete_user(
    State(state): State<AppState>,
    CurrentUser(current_user): CurrentUser,
    Path(user_id): Path<Uuid>,
) -> impl IntoResponse {
    if let Some(err_resp) = require_superuser(&current_user) {
        return err_resp;
    }

    let exists = sqlx::query_scalar::<_, Uuid>(r#"SELECT id FROM "user" WHERE id = $1"#)
        .bind(user_id)
        .fetch_optional(&state.db)
        .await;

    match exists {
        Ok(None) => {
            return (
                StatusCode::NOT_FOUND,
                Json(serde_json::json!({ "detail": "User not found" })),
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
        Ok(Some(_)) => {}
    }

    if user_id == current_user.id {
        return (
            StatusCode::FORBIDDEN,
            Json(serde_json::json!({ "detail": "Super users are not allowed to delete themselves" })),
        )
            .into_response();
    }

    let _ = sqlx::query(r#"DELETE FROM item WHERE owner_id = $1"#)
        .bind(user_id)
        .execute(&state.db)
        .await;

    match sqlx::query(r#"DELETE FROM "user" WHERE id = $1"#)
        .bind(user_id)
        .execute(&state.db)
        .await
    {
        Ok(_) => (
            StatusCode::OK,
            Json(serde_json::json!({ "message": "User deleted successfully" })),
        )
            .into_response(),
        Err(e) => (
            StatusCode::INTERNAL_SERVER_ERROR,
            Json(serde_json::json!({ "detail": format!("Database error: {e}") })),
        )
            .into_response(),
    }
}

#[derive(Debug, Deserialize)]
pub struct SocialLoginPayload {
    pub email: String,
    pub token: String,
    pub full_name: Option<String>,
}

#[derive(Debug, Deserialize)]
pub struct UserSignupPayload {
    pub email: String,
    pub password: String,
    pub full_name: Option<String>,
}

#[derive(Debug, Deserialize)]
pub struct NewPasswordPayload {
    pub token: String,
    pub new_password: String,
}

#[derive(Debug, Serialize, Deserialize)]
struct PasswordResetClaims {
    sub: String,
    exp: usize,
    nbf: usize,
}

#[derive(Debug, Deserialize)]
struct FirebaseClaims {
    email: Option<String>,
    name: Option<String>,
}

async fn verify_firebase_id_token_claims(
    http: &reqwest::Client,
    token: &str,
) -> Option<FirebaseClaims> {
    let header = jsonwebtoken::decode_header(token).ok()?;
    let kid = header.kid?;
    let jwks_url = "https://www.googleapis.com/service_accounts/v1/jwk/securetoken@system.gserviceaccount.com";
    let resp = http.get(jwks_url).send().await.ok()?;
    if !resp.status().is_success() {
        return None;
    }
    let jwks: jsonwebtoken::jwk::JwkSet = resp.json().await.ok()?;
    let jwk = jwks.find(&kid)?;
    let key = jsonwebtoken::DecodingKey::from_jwk(jwk).ok()?;
    let mut val = jsonwebtoken::Validation::new(jsonwebtoken::Algorithm::RS256);
    val.validate_aud = false;
    jsonwebtoken::decode::<FirebaseClaims>(token, &key, &val)
        .ok()
        .map(|d| d.claims)
}

pub async fn login_social(
    State(state): State<AppState>,
    Json(mut body): Json<SocialLoginPayload>,
) -> impl IntoResponse {
    let clean_email = body.email.trim().to_lowercase();
    if let Some(claims) = verify_firebase_id_token_claims(&state.http, &body.token).await {
        if let Some(token_email) = claims.email
            && token_email.trim().to_lowercase() != clean_email
        {
            return (
                StatusCode::BAD_REQUEST,
                Json(serde_json::json!({ "detail": "Token email does not match requested email" })),
            )
                .into_response();
        }
        if body.full_name.is_none() {
            body.full_name = claims.name;
        }
    }

    let existing = sqlx::query_as::<_, UserRow>(
        r#"SELECT id, email, is_active, is_superuser, full_name, hashed_password, created_at
           FROM "user" WHERE lower(email) = $1"#,
    )
    .bind(&clean_email)
    .fetch_optional(&state.db)
    .await;

    let user = match existing {
        Ok(Some(u)) => {
            if !u.is_active {
                return (
                    StatusCode::BAD_REQUEST,
                    Json(serde_json::json!({ "detail": "Inactive user" })),
                )
                    .into_response();
            }
            u
        }
        Ok(None) => {
            let random_pw = Uuid::new_v4().to_string();
            let hashed = match tokio::task::spawn_blocking(move || hash_password(&random_pw)).await {
                Ok(Ok(h)) => h,
                _ => {
                    return (
                        StatusCode::INTERNAL_SERVER_ERROR,
                        Json(serde_json::json!({ "detail": "Password hashing failed" })),
                    )
                        .into_response();
                }
            };
            let now = chrono::Utc::now();
            match sqlx::query_as::<_, UserRow>(
                r#"INSERT INTO "user" (id, email, is_active, is_superuser, full_name, hashed_password, created_at)
                   VALUES ($1, $2, true, false, $3, $4, $5)
                   RETURNING id, email, is_active, is_superuser, full_name, hashed_password, created_at"#,
            )
            .bind(Uuid::new_v4())
            .bind(&clean_email)
            .bind(&body.full_name)
            .bind(hashed)
            .bind(now)
            .fetch_one(&state.db)
            .await
            {
                Ok(u) => u,
                Err(e) => {
                    return (
                        StatusCode::INTERNAL_SERVER_ERROR,
                        Json(serde_json::json!({ "detail": format!("Database error: {e}") })),
                    )
                        .into_response();
                }
            }
        }
        Err(e) => {
            return (
                StatusCode::INTERNAL_SERVER_ERROR,
                Json(serde_json::json!({ "detail": format!("Database error: {e}") })),
            )
                .into_response();
        }
    };

    match crate::auth::create_access_token(
        user.id,
        &state.settings.secret_key,
        state.settings.access_token_expire_minutes,
    ) {
        Ok(token) => (
            StatusCode::OK,
            Json(serde_json::json!({
                "access_token": token,
                "token_type": "bearer",
            })),
        )
            .into_response(),
        Err(e) => (
            StatusCode::INTERNAL_SERVER_ERROR,
            Json(serde_json::json!({ "detail": format!("{e}") })),
        )
            .into_response(),
    }
}

pub async fn signup_user(
    State(state): State<AppState>,
    Json(user_in): Json<UserSignupPayload>,
) -> impl IntoResponse {
    let clean_email = user_in.email.trim().to_lowercase();
    if clean_email.len() > 255 {
        return (
            StatusCode::BAD_REQUEST,
            Json(serde_json::json!({ "detail": "Email exceeds maximum length of 255 characters" })),
        )
            .into_response();
    }
    if user_in.password.trim().is_empty() {
        return (
            StatusCode::BAD_REQUEST,
            Json(serde_json::json!({ "detail": "Password cannot be empty" })),
        )
            .into_response();
    }

    let exists = sqlx::query_scalar::<_, Option<Uuid>>(
        r#"SELECT id FROM "user" WHERE lower(email) = $1"#,
    )
    .bind(&clean_email)
    .fetch_optional(&state.db)
    .await
    .ok()
    .flatten()
    .is_some();

    if exists {
        return (
            StatusCode::BAD_REQUEST,
            Json(serde_json::json!({ "detail": "The user with this email already exists in the system" })),
        )
            .into_response();
    }

    let pw = user_in.password.clone();
    let hashed = match tokio::task::spawn_blocking(move || hash_password(&pw)).await {
        Ok(Ok(h)) => h,
        _ => {
            return (
                StatusCode::INTERNAL_SERVER_ERROR,
                Json(serde_json::json!({ "detail": "Password hashing failed" })),
            )
                .into_response();
        }
    };

    match sqlx::query_as::<_, UserRow>(
        r#"INSERT INTO "user" (id, email, is_active, is_superuser, full_name, hashed_password, created_at)
           VALUES ($1, $2, true, false, $3, $4, $5)
           RETURNING id, email, is_active, is_superuser, full_name, hashed_password, created_at"#,
    )
    .bind(Uuid::new_v4())
    .bind(&clean_email)
    .bind(&user_in.full_name)
    .bind(hashed)
    .bind(chrono::Utc::now())
    .fetch_one(&state.db)
    .await
    {
        Ok(u) => (StatusCode::OK, Json(u)).into_response(),
        Err(e) => (
            StatusCode::INTERNAL_SERVER_ERROR,
            Json(serde_json::json!({ "detail": format!("Database error: {e}") })),
        )
            .into_response(),
    }
}

fn generate_reset_token(email: &str, secret_key: &str) -> Result<String, String> {
    let now = chrono::Utc::now().timestamp() as usize;
    let claims = PasswordResetClaims {
        sub: email.to_string(),
        nbf: now,
        exp: now + 48 * 3600,
    };
    jsonwebtoken::encode(
        &jsonwebtoken::Header::default(),
        &claims,
        &jsonwebtoken::EncodingKey::from_secret(secret_key.as_bytes()),
    )
    .map_err(|e| e.to_string())
}

fn verify_reset_token(token: &str, secret_key: &str) -> Option<String> {
    let mut val = jsonwebtoken::Validation::new(jsonwebtoken::Algorithm::HS256);
    val.validate_exp = true;
    jsonwebtoken::decode::<PasswordResetClaims>(
        token,
        &jsonwebtoken::DecodingKey::from_secret(secret_key.as_bytes()),
        &val,
    )
    .ok()
    .map(|d| d.claims.sub)
}

pub async fn recover_password(
    State(state): State<AppState>,
    Path(email): Path<String>,
) -> impl IntoResponse {
    let clean_email = email.trim().to_lowercase();
    let user_exists = sqlx::query_scalar::<_, Option<Uuid>>(
        r#"SELECT id FROM "user" WHERE lower(email) = $1"#,
    )
    .bind(&clean_email)
    .fetch_optional(&state.db)
    .await
    .ok()
    .flatten()
    .is_some();

    if user_exists
        && let Ok(token) = generate_reset_token(&clean_email, &state.settings.secret_key)
        && let Ok(api_key) = std::env::var("RESEND_API_KEY")
        && !api_key.trim().is_empty()
    {
        let from_addr = std::env::var("EMAILS_FROM_EMAIL")
            .unwrap_or_else(|_| "noreply@vistocks.local".to_string());
        let _ = state
            .http
            .post("https://api.resend.com/emails")
            .bearer_auth(api_key)
            .json(&serde_json::json!({
                "from": from_addr,
                "to": [clean_email],
                "subject": "Vistocks - Password recovery",
                "html": format!("<p>Use this token to reset your password: <code>{token}</code></p>")
            }))
            .send()
            .await;
    }

    (
        StatusCode::OK,
        Json(serde_json::json!({
            "message": "If that email is registered, we sent a password recovery link"
        })),
    )
        .into_response()
}

pub async fn reset_password(
    State(state): State<AppState>,
    Json(body): Json<NewPasswordPayload>,
) -> impl IntoResponse {
    let Some(email) = verify_reset_token(&body.token, &state.settings.secret_key) else {
        return (
            StatusCode::BAD_REQUEST,
            Json(serde_json::json!({ "detail": "Invalid token" })),
        )
            .into_response();
    };

    let user = sqlx::query_as::<_, UserRow>(
        r#"SELECT id, email, is_active, is_superuser, full_name, hashed_password, created_at
           FROM "user" WHERE lower(email) = $1"#,
    )
    .bind(email.trim().to_lowercase())
    .fetch_optional(&state.db)
    .await
    .ok()
    .flatten();

    let Some(u) = user else {
        return (
            StatusCode::BAD_REQUEST,
            Json(serde_json::json!({ "detail": "Invalid token" })),
        )
            .into_response();
    };
    if !u.is_active {
        return (
            StatusCode::BAD_REQUEST,
            Json(serde_json::json!({ "detail": "Inactive user" })),
        )
            .into_response();
    }

    let pw = body.new_password.clone();
    let hashed = match tokio::task::spawn_blocking(move || hash_password(&pw)).await {
        Ok(Ok(h)) => h,
        _ => {
            return (
                StatusCode::INTERNAL_SERVER_ERROR,
                Json(serde_json::json!({ "detail": "Password hashing failed" })),
            )
                .into_response();
        }
    };

    match sqlx::query(r#"UPDATE "user" SET hashed_password = $1 WHERE id = $2"#)
        .bind(hashed)
        .bind(u.id)
        .execute(&state.db)
        .await
    {
        Ok(_) => (
            StatusCode::OK,
            Json(serde_json::json!({ "message": "Password updated successfully" })),
        )
            .into_response(),
        Err(e) => (
            StatusCode::INTERNAL_SERVER_ERROR,
            Json(serde_json::json!({ "detail": format!("Database error: {e}") })),
        )
            .into_response(),
    }
}

pub async fn recover_password_html_content(
    State(state): State<AppState>,
    CurrentUser(current_user): CurrentUser,
    Path(email): Path<String>,
) -> impl IntoResponse {
    if let Some(err_resp) = require_superuser(&current_user) {
        return err_resp;
    }
    let clean_email = email.trim().to_lowercase();
    let user = sqlx::query_as::<_, UserRow>(
        r#"SELECT id, email, is_active, is_superuser, full_name, hashed_password, created_at
           FROM "user" WHERE lower(email) = $1"#,
    )
    .bind(&clean_email)
    .fetch_optional(&state.db)
    .await
    .ok()
    .flatten();

    let Some(u) = user else {
        return (
            StatusCode::NOT_FOUND,
            Json(serde_json::json!({ "detail": "The user with this username does not exist in the system." })),
        )
            .into_response();
    };

    let token = generate_reset_token(&u.email, &state.settings.secret_key).unwrap_or_default();
    let html = format!(
        "<html><body><h1>Password Recovery</h1><p>Email: {}</p><p>Token: <code>{}</code></p></body></html>",
        u.email, token
    );
    axum::response::Html(html).into_response()
}
