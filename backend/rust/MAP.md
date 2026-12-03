# Migration Map — `backend` → Rust

## Goal
Port the entire `backend/` (HTTP server, worker, cron, CLI, and all 8 domains) and operational Python scripts to standalone Rust, keeping `frontend/` (webapp) and `apps/vistock/` (mobile) untouched and 100% API-compatible.

## ADR Index
See [DECISIONS.md](DECISIONS.md):
- `ADR-001`: Scope (Exclude Mobile & Webapp)
- `ADR-002`: Whole-App Migration Shape (`axum` Front Door + Unit-by-Unit Port)
- `ADR-003`: Core Rust Stack (Web, DB, Auth, HTTP, Templates)
- `ADR-004`: Domain-Specific & Quant/Data Dependencies
- `ADR-005`: Equivalence Bar & Checkpoints

## Out of Scope
- `frontend/` (Nuxt 3 webapp)
- `apps/vistock/` (Expo mobile app)
- `packages/` (shared JS/TS packages)

## Infrastructure & Front Door
- `rust/app/` (`axum` front door + workspace binary): `in_progress` (compiles cleanly; `/api/v1/utils/health-check/` ported, fallback proxy to FastAPI)
- `rust/app-cases/` (whole-app HTTP/CLI recordings): `open`

## Units

| Wave | Unit | Status | Crate / Notes |
| ---: | --- | --- | --- |
| 0 | `app/domains/quant/domain/indicators.py` (all 31 functions) | `done` | `rust/quant-indicators-rs` — `gate` passed (158/158) |
| 0 | `app/domains/iboard/domain/` | `done` | `rust/domain-rs` — `gate` passed (1301/1301) |
| 0 | `app/domains/fundamental/application/jobs/` | `open` | DB + vnstock I/O job → `vistocks-backend` (`sqlx`) |
| 0 | `app/domains/identity/domain/` | `in_progress` | `rust/app/src/auth.rs` (`UserRow`) |
| 0 | `app/domains/identity/application/` | `in_progress` | `rust/app/src/routes/identity.rs` + `items.rs` |
| 0 | `app/domains/market_data/application/jobs/` | `open` | DB + vnstock I/O job → `vistocks-backend` (`sqlx`) |
| 0 | `app/domains/simulation/domain/` | `done` | `rust/simulation-domain-rs` — `gate` passed (324/324) |
| 0 | `app/domains/iboard/infrastructure/` | `open` | Caution (331 lines, readiness 76) |
| 0 | `app/domains/market_data/infrastructure/` | `open` | Caution (390 lines, readiness 76) |
| 0 | `app/domains/fundamental/domain/` | `open` | Caution (437 lines, readiness 68) |
| 0 | `app/domains/market_data/domain/` | `open` | Caution (529 lines, readiness 65) |
| 0 | `app/domains/fundamental/application/` | `open` | Caution (1175 lines, readiness 42) |
| 0 | `app/domains/quant/application/engines/` | `open` | Caution (1440 lines, readiness 34) |
| 0 | `app/domains/dnse/` | `open` | Caution (1119 lines, readiness 18) |
| 0 | `app/core/` | `open` | Caution (669 lines, readiness 16) |
| 0 | `app/domains/simulation/application/` (`margin_calculator.py`) | `done` (partial) | `rust/simulation-margin-rs` — `gate` passed (1123/1123) |
| 0 | `app/domains/quant/application/` | `open` | Caution (1720 lines, readiness 4) |
| 0 | `app/domains/quant/domain/` (remaining) | `open` | Caution (1357 lines, readiness 4) |
| 0 | `app/domains/market_data/application/` | `open` | Caution (3436 lines, readiness 0) |
| 0 | `app/domains/quant/application/daemon/` | `open` | Caution (3189 lines, readiness 0) |
| 0 | `app/domains/vnstock/` | `open` | Caution (2476 lines, readiness 0) |
| 0 | `app/domains/iboard/application/` | `open` | Blocked (FastAPI, 1916 lines) -> `axum` |
| 0 | `app/` & `app/api/` & `*/presentation/` | `in_progress` | `vistocks-backend` (`system`, `identity`, `items`, `simulation` core routes wired; fallback proxy for remaining routes) |
| 1 | `app/cron/` | `open` | Ready (280 lines, readiness 95) |
| 1 | `app/cli/` | `open` | Caution (158 lines, readiness 93) |
| 1 | `app/domains/fundamental/`, `quant/`, `simulation/` | `open` | Ready (package facades) |
| 1 | `app/alembic/` & `app/alembic/versions/` | `open` | `sqlx` migrations |
| 1 | `scripts/` | `open` | Caution (371 lines, readiness 76) |
