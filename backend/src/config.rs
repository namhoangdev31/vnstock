use std::env;
use std::path::Path;
use url::Url;

#[derive(Clone, Debug)]
pub struct Settings {
    pub environment: String,
    pub project_name: String,
    pub api_v1_str: String,
    pub secret_key: String,
    pub access_token_expire_minutes: i64,
    pub database_url: String,
    pub db_pool_size: u32,
    pub upstream_url: String,
    pub listen_addr: String,
    pub cors_origins: Vec<String>,
}

fn env_non_empty(key: &str) -> Option<String> {
    env::var(key).ok().and_then(|v| {
        let trimmed = v.trim();
        if trimmed.is_empty() {
            None
        } else {
            Some(trimmed.to_string())
        }
    })
}

pub fn normalize_postgres_url(raw: &str) -> Result<String, String> {
    let replaced = if let Some(rest) = raw.strip_prefix("postgresql+psycopg://") {
        format!("postgresql://{rest}")
    } else if let Some(rest) = raw.strip_prefix("postgres://") {
        format!("postgresql://{rest}")
    } else {
        raw.to_string()
    };

    let parsed = Url::parse(&replaced).map_err(|e| format!("Invalid DATABASE_URL: {e}"))?;
    for (k, _) in parsed.query_pairs() {
        if k.eq_ignore_ascii_case("pgbouncer") {
            return Err("DATABASE_URL must not contain pgbouncer=true".to_string());
        }
    }
    Ok(replaced)
}

impl Settings {
    pub fn from_env() -> Result<Self, String> {
        for candidate in [".env", "../.env", "../../.env", "../../../.env"] {
            if Path::new(candidate).is_file() {
                let _ = dotenvy::from_path(candidate);
                break;
            }
        }

        let environment = env_non_empty("FASTAPI_ENV").unwrap_or_else(|| "local".to_string());
        let project_name =
            env_non_empty("PROJECT_NAME").unwrap_or_else(|| "Vistocks".to_string());
        let api_v1_str = env_non_empty("API_V1_STR").unwrap_or_else(|| "/api/v1".to_string());
        let secret_key = env_non_empty("SECRET_KEY")
            .ok_or_else(|| "SECRET_KEY is required".to_string())?;
        if environment != "development" && secret_key == "changethis" {
            return Err("SECRET_KEY must not be 'changethis' outside development".to_string());
        }

        let access_token_expire_minutes = env_non_empty("ACCESS_TOKEN_EXPIRE_MINUTES")
            .and_then(|v| v.parse::<i64>().ok())
            .unwrap_or(60 * 24 * 8);

        let raw_db = env_non_empty("DATABASE_URL")
            .ok_or_else(|| "DATABASE_URL is required".to_string())?;
        let database_url = normalize_postgres_url(&raw_db)?;

        let db_pool_size = env_non_empty("DB_POOL_SIZE")
            .and_then(|v| v.parse::<u32>().ok())
            .unwrap_or(20);

        let upstream_url = env_non_empty("RUST_ANYTHING_UPSTREAM_URL")
            .unwrap_or_else(|| "http://127.0.0.1:8800".to_string());
        let listen_addr = env_non_empty("RUST_LISTEN_ADDR")
            .unwrap_or_else(|| "0.0.0.0:8801".to_string());

        let cors_origins = env_non_empty("BACKEND_CORS_ORIGINS")
            .map(|s| {
                s.split(',')
                    .map(|item| item.trim().trim_matches('"').trim_matches('\'').to_string())
                    .filter(|item| !item.is_empty())
                    .collect()
            })
            .unwrap_or_default();

        Ok(Self {
            environment,
            project_name,
            api_v1_str,
            secret_key,
            access_token_expire_minutes,
            database_url,
            db_pool_size,
            upstream_url,
            listen_addr,
            cors_origins,
        })
    }
}
