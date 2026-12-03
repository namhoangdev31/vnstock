# Core Dependencies Research (`db.py`, `config.py`, `security.py`)

## Summary
- **PostgreSQL (`sqlmodel`/`sqlalchemy`) → `sqlx`**:
  - Use `sqlx` (`postgres`, `runtime-tokio`, `tls-rustls`, `uuid`, `chrono`, `json`).
  - Strip `+psycopg` from `DATABASE_URL` (`postgresql+psycopg://` → `postgresql://`).
  - Set `PgConnectOptions::statement_cache_capacity(0)` for PgBouncer compatibility (`prepare_threshold: None` equivalent).
  - Existing float columns are `DOUBLE PRECISION` (`f64`), not `NUMERIC`.
- **Settings (`pydantic-settings`) → `dotenvy` + custom loader / `figment`**:
  - `env_ignore_empty=True` means empty env vars (`KEY=`) must be filtered before deserializing.
  - Reject `"changethis"` for `SECRET_KEY`, DB password, and `FIRST_SUPERUSER_PASSWORD` outside `FASTAPI_ENV=development`.
- **JWT (`PyJWT`) → `jsonwebtoken`**:
  - `HS256` with `SECRET_KEY`; `exp` is UTC Unix epoch (`Utc::now().timestamp() + ttl_secs`); `sub` is stringified `Uuid`.
- **Passwords (`pwdlib` Argon2 + Bcrypt) → `argon2` + `bcrypt`**:
  - Dispatch on `$argon2` vs `$2a$/$2b$/$2y$`, re-hash legacy Bcrypt hashes on login, run dummy hash check on unknown email, offload to `spawn_blocking`.
- **Timezones (`VN_TZ`) → `chrono` + `chrono-tz` (`Asia::Ho_Chi_Minh`)**:
  - Store `TIMESTAMPTZ` (`DateTime<Utc>`), convert explicitly to `Asia::Ho_Chi_Minh` for session/trading-day logic.
