use argon2::{
    password_hash::{PasswordHash, PasswordHasher, PasswordVerifier, SaltString},
    Argon2,
};
use axum::{
    extract::FromRequestParts,
    http::{request::Parts, StatusCode},
    response::{IntoResponse, Response},
    Json,
};
use chrono::{DateTime, Utc};
use jsonwebtoken::{decode, encode, Algorithm, DecodingKey, EncodingKey, Header, Validation};
use serde::{Deserialize, Serialize};
use uuid::Uuid;

use crate::AppState;

const DUMMY_ARGON2_HASH: &str =
    "$argon2id$v=19$m=65536,t=3,p=4$c29tZXNhbHR2YWx1ZQ$AAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAA";

#[derive(Debug, Serialize, Deserialize)]
pub struct TokenClaims {
    pub sub: String,
    pub exp: usize,
}

#[derive(Debug, Clone, Serialize, sqlx::FromRow)]
pub struct UserRow {
    pub id: Uuid,
    pub email: String,
    pub is_active: bool,
    pub is_superuser: bool,
    pub full_name: Option<String>,
    #[serde(skip_serializing)]
    pub hashed_password: String,
    pub created_at: Option<DateTime<Utc>>,
}

pub fn create_access_token(
    subject: Uuid,
    secret_key: &str,
    expires_minutes: i64,
) -> Result<String, jsonwebtoken::errors::Error> {
    let exp = (Utc::now().timestamp() + expires_minutes * 60) as usize;
    let claims = TokenClaims {
        sub: subject.to_string(),
        exp,
    };
    encode(
        &Header::new(Algorithm::HS256),
        &claims,
        &EncodingKey::from_secret(secret_key.as_bytes()),
    )
}

pub fn decode_access_token(
    token: &str,
    secret_key: &str,
) -> Result<TokenClaims, jsonwebtoken::errors::Error> {
    let mut validation = Validation::new(Algorithm::HS256);
    validation.validate_exp = true;
    let data = decode::<TokenClaims>(
        token,
        &DecodingKey::from_secret(secret_key.as_bytes()),
        &validation,
    )?;
    Ok(data.claims)
}

pub fn hash_password(password: &str) -> Result<String, String> {
    let salt = SaltString::generate(&mut argon2::password_hash::rand_core::OsRng);
    Argon2::default()
        .hash_password(password.as_bytes(), &salt)
        .map(|h| h.to_string())
        .map_err(|e| format!("Password hash error: {e}"))
}

pub fn verify_and_update_password(password: &str, hashed: &str) -> (bool, Option<String>) {
    if hashed.starts_with("$argon2") {
        let Ok(parsed) = PasswordHash::new(hashed) else {
            return (false, None);
        };
        let ok = Argon2::default()
            .verify_password(password.as_bytes(), &parsed)
            .is_ok();
        return (ok, None);
    }
    if hashed.starts_with("$2a$") || hashed.starts_with("$2b$") || hashed.starts_with("$2y$") {
        let ok = bcrypt::verify(password, hashed).unwrap_or(false);
        if ok {
            let updated = hash_password(password).ok();
            return (true, updated);
        }
        return (false, None);
    }
    (false, None)
}

pub fn verify_dummy_password(password: &str) {
    if let Ok(parsed) = PasswordHash::new(DUMMY_ARGON2_HASH) {
        let _ = Argon2::default().verify_password(password.as_bytes(), &parsed);
    }
}

pub struct AuthError {
    pub status: StatusCode,
    pub detail: String,
}

impl IntoResponse for AuthError {
    fn into_response(self) -> Response {
        (
            self.status,
            Json(serde_json::json!({ "detail": self.detail })),
        )
            .into_response()
    }
}

pub struct CurrentUser(pub UserRow);

impl FromRequestParts<AppState> for CurrentUser {
    type Rejection = AuthError;

    async fn from_request_parts(
        parts: &mut Parts,
        state: &AppState,
    ) -> Result<Self, Self::Rejection> {
        let auth_header = parts
            .headers
            .get(axum::http::header::AUTHORIZATION)
            .and_then(|v| v.to_str().ok())
            .ok_or_else(|| AuthError {
                status: StatusCode::UNAUTHORIZED,
                detail: "Not authenticated".to_string(),
            })?;

        let token = auth_header
            .strip_prefix("Bearer ")
            .or_else(|| auth_header.strip_prefix("bearer "))
            .ok_or_else(|| AuthError {
                status: StatusCode::UNAUTHORIZED,
                detail: "Not authenticated".to_string(),
            })?;

        let claims = decode_access_token(token, &state.settings.secret_key).map_err(|_| {
            AuthError {
                status: StatusCode::FORBIDDEN,
                detail: "Could not validate credentials".to_string(),
            }
        })?;

        let user_id = Uuid::parse_str(&claims.sub).map_err(|_| AuthError {
            status: StatusCode::FORBIDDEN,
            detail: "Could not validate credentials".to_string(),
        })?;

        let user = sqlx::query_as::<_, UserRow>(
            r#"SELECT id, email, is_active, is_superuser, full_name, hashed_password, created_at
               FROM "user" WHERE id = $1"#,
        )
        .bind(user_id)
        .fetch_optional(&state.db)
        .await
        .map_err(|e| AuthError {
            status: StatusCode::INTERNAL_SERVER_ERROR,
            detail: format!("Database error: {e}"),
        })?
        .ok_or_else(|| AuthError {
            status: StatusCode::NOT_FOUND,
            detail: "User not found".to_string(),
        })?;

        if !user.is_active {
            return Err(AuthError {
                status: StatusCode::BAD_REQUEST,
                detail: "Inactive user".to_string(),
            });
        }

        Ok(CurrentUser(user))
    }
}
