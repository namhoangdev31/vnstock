# Architectural Decisions — `backend` → Rust

## ADR-001: Scope (Exclude Mobile & Webapp)
Status: accepted (2026-11-30)
Context: The repository contains `frontend/` (Nuxt 3 webapp), `apps/vistock/` (Expo mobile app), `packages/`, `backend/` (Python FastAPI + quant/market_data/simulation/fundamental/identity), and `scripts/`. The user requested porting everything to Rust except mobile and webapp.
Decision: Port `backend/` (187 files, 30,592 lines, 44 units: HTTP server, worker, cron, CLI, and all 8 domains) and Python operational scripts in `scripts/`. Keep `frontend/`, `apps/vistock/`, and `packages/` untouched.
Consequences: All HTTP routes, status codes, JSON schemas, and WebSocket protocols consumed by `frontend/` and `apps/vistock/` MUST remain 100% compatible.

## ADR-002: Whole-App Migration Shape (`axum` Front Door + Unit-by-Unit Port)
Status: accepted (2026-11-30)
Context: `backend/` is a 30,592-line server with 12 entry points (`app/main.py`, `app/worker.py`, `app/cron/*`, `app/cli/*`). Rewriting everything in one shot risks breaking the app.
Decision: Follow the `rust-anything` whole-app workflow: scaffold `backend/rust/app/` as an `axum` front door in front of FastAPI, port units wave-by-wave (with `rust-anything gate` passing on every unit), wire routes/commands into `rust/app/`, and `lift` to a standalone pure Rust binary once fallback rate reaches 0.
Consequences: The system stays runnable at every step. Existing PyO3 unit crates (like `compute-adf-stationarity-rs`) are reused and integrated into the Rust workspace.

## ADR-003: Core Rust Stack (Web, DB, Auth, HTTP, Templates)
Status: accepted (2026-11-30)
Context: `backend/` uses `fastapi`, `sqlmodel`/`sqlalchemy`/`alembic`, `pyjwt`, `pwdlib`, `jinja2`, `httpx`, `typer`, `pydantic-settings`.
Decision:
- HTTP server & WebSockets: `axum` + `tokio` + `tower-http`
- Database & migrations: `sqlx` (PostgreSQL) + `sqlx migrate` (preserving existing Alembic schema)
- Auth & passwords: `jsonwebtoken` + `argon2`
- Serialization & validation: `serde` + `serde_json` + `garde`
- HTTP client & templates & CLI: `reqwest`, `minijinja`, `clap`
Consequences: ORM models and queries are ported explicitly to `sqlx` structs and queries, preserving exact column names, types, and `VN_TZ` (`Asia/Ho_Chi_Minh`) timestamps.

## ADR-004: Domain-Specific & Quant/Data Dependencies
Status: accepted (2026-11-30)
Context: `backend/` uses `numpy`, `scipy`, `pandas`, `statsmodels`, `arch`, `scikit-learn`, `lightgbm`, `optuna`, `vnstock`, `vnai`, `dnse-sdk-openapi`, `firebase-admin`.
Decision: Research each dependency into `backend/rust/research/<topic>.md` before porting units that use it. Pure math/technical indicators/simulation engines are ported directly to native Rust (`ndarray`/pure Rust). Network-based providers (DNSE, iBoard, Firebase REST) use `reqwest` / `tokio-tungstenite`. Where no 1:1 Rust crate exists (`vnstock`, `lightgbm`, `arch`), evaluate a pure-Rust implementation vs a thin temporary Python/PyO3 adapter until replaced.
Consequences: No silent hand-rolling of missing crates; every numerical/statistical port is verified with `rust-anything diff` and `gate`.

## ADR-005: Equivalence Bar & Checkpoints
Status: accepted (2026-11-30)
Context: Numerical algorithms (SVD, GARCH, ML) exhibit IEEE-754 floating-point differences across implementations.
Decision: Use `--float-tolerance 1e-9` (or `1e-12` for tight linear algebra) on numeric units, and document any unavoidable rank-deficient roundoff noise in `known-diffs.jsonl`. Stop at wave/domain checkpoints to report progress and `rust-anything map --write` status.
Consequences: Every ported unit must pass `rust-anything gate` before being wired or marked `done`.
