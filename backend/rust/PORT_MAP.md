# Port map: backend

4 of 44 units have a Rust port; no original changed since it was recorded.

## Ports

| Unit | Crate | In Rust | Kept in the original | Cases | Last diff | Original |
| --- | --- | --- | --- | ---: | ---: | --- |
| `app/domains/iboard/domain/` | `rust/domain-rs` | `safe_num`, `classify_price_status`, `build_order_book_levels`, `parse_live_price_block`, `parse_eod_price_block`, `make_stock_row`, `compute_market_breadth` | - | 1301 | 1301/1301 | unchanged |
| `app/domains/quant/domain/indicators.py` | `rust/compute-adf-stationarity-rs` | `compute_adf_stationarity` | `compute_rsi`, `compute_macd`, `compute_bollinger_bands`, `compute_atr`, `compute_vwap`, `compute_parkinson_volatility`, `compute_historical_volatility`, `compute_camarilla_pivots`, `compute_zscore`, `compute_rsi_smooth`, `detect_market_regime`, `compute_sma`, `compute_roc`, `compute_linear_regression_slope`, `compute_adaptive_zscore`, `compute_entropy`, `compute_exponential_smoothing`, `compute_linear_regression_slope_v2`, `normalize_flow_robust`, `compute_historical_volatility_v2`, `detect_support_resistance`, `detect_market_regime_gmm`, `compute_garch_volatility`, `compute_basis_zscore_scipy`, `simulate_t1_qmc_sobol`, `predict_atc_lgbm`, `simulate_monte_carlo_scipy`, `compute_t2_pressure_scipy`, `compute_engine_correlation`, `optimize_engine_weights_from_errors` | 220 | 220/220 | unchanged |
| `app/domains/quant/domain/indicators.py` | `rust/quant-indicators-rs` | `compute_rsi`, `compute_macd`, `compute_bollinger_bands`, `compute_atr`, `compute_vwap`, `compute_parkinson_volatility`, `compute_historical_volatility`, `compute_camarilla_pivots`, `compute_zscore`, `compute_rsi_smooth`, `detect_market_regime`, `compute_sma`, `compute_roc`, `compute_linear_regression_slope`, `compute_adaptive_zscore`, `compute_entropy`, `compute_exponential_smoothing`, `compute_linear_regression_slope_v2`, `normalize_flow_robust`, `compute_historical_volatility_v2`, `detect_support_resistance`, `detect_market_regime_gmm`, `compute_adf_stationarity`, `compute_garch_volatility`, `compute_basis_zscore_scipy`, `simulate_t1_qmc_sobol`, `predict_atc_lgbm`, `simulate_monte_carlo_scipy`, `compute_t2_pressure_scipy`, `compute_engine_correlation`, `optimize_engine_weights_from_errors` | - | 158 | 158/158 | unchanged |
| `app/domains/simulation/application/margin_calculator.py` | `rust/simulation-margin-rs` | `calculate_required_margin`, `calculate_unrealized_pnl`, `check_margin_status`, `compute_margin_ratio`, `total_derivative_position_value` | - | 1123 | 1123/1123 | unchanged |
| `app/domains/simulation/domain/` | `rust/simulation-domain-rs` | `derivative_pnl`, `round_money` | `SimulationError`, `Portfolio`, `Order`, `Position`, `Trade`, `EquitySettlementLedger`, `SettlementStatus`, `SettlementService`, `VietnamHolidayCalendar` | 324 | 324/324 | unchanged |

## Not ported yet

In the order `analyze` suggests.

| Unit | Status | Lines | Exports | Readiness |
| --- | --- | ---: | ---: | ---: |
| `app/domains/fundamental/application/jobs/` | ready | 104 | 1 | 96 |
| `app/cron/` | ready | 280 | 6 | 95 |
| `app/domains/identity/application/` | ready | 176 | 23 | 86 |
| `app/domains/market_data/application/jobs/` | ready | 205 | 3 | 83 |
| `app/alembic/` | ready | 59 | 3 | 99 |
| `app/cli/` | caution | 158 | 8 | 93 |
| `app/domains/iboard/infrastructure/` | caution | 331 | 2 | 76 |
| `app/domains/fundamental/` | ready | 103 | 0 | 100 |
| `app/domains/quant/` | ready | 67 | 0 | 100 |
| `app/domains/vnstock/presentation/` | blocked | 83 | 0 | 85 |
| `app/domains/identity/domain/` | caution | 38 | 4 | 89 |
| `app/domains/market_data/infrastructure/` | caution | 390 | 4 | 76 |
| `app/domains/fundamental/presentation/` | blocked | 539 | 0 | 64 |
| `app/domains/simulation/` | ready | 29 | 0 | 100 |
| `app/domains/simulation/presentation/` | blocked | 357 | 0 | 72 |
| `app/api/` | blocked | 165 | 0 | 70 |
| `app/domains/dnse/presentation/` | blocked | 109 | 0 | 83 |
| `app/domains/fundamental/domain/` | caution | 437 | 17 | 68 |
| `app/domains/iboard/` | ready | 15 | 0 | 100 |
| `scripts/` | caution | 371 | 2 | 76 |
| `app/domains/` | ready | 1 | 0 | 100 |
| `app/domains/identity/` | ready | 3 | 0 | 100 |
| `app/domains/identity/infrastructure/` | ready | 1 | 0 | 100 |
| `app/domains/market_data/` | ready | 5 | 0 | 100 |
| `app/domains/iboard/presentation/` | blocked | 145 | 0 | 76 |
| `app/domains/market_data/domain/` | caution | 529 | 19 | 65 |
| `app/domains/identity/presentation/` | blocked | 447 | 0 | 71 |
| `app/domains/market_data/presentation/` | blocked | 442 | 0 | 63 |
| `app/domains/fundamental/application/` | caution | 1175 | 29 | 42 |
| `app/` | blocked | 547 | 0 | 33 |
| `app/domains/quant/application/engines/` | caution | 1440 | 4 | 34 |
| `app/domains/quant/presentation/` | blocked | 723 | 0 | 48 |
| `app/domains/dnse/` | caution | 1119 | 9 | 18 |
| `app/core/` | caution | 669 | 32 | 16 |
| `app/domains/quant/application/` | caution | 1720 | 31 | 4 |
| `app/domains/iboard/application/` | blocked | 1916 | 0 | 0 |
| `app/domains/market_data/application/` | caution | 3436 | 16 | 0 |
| `app/domains/quant/application/daemon/` | caution | 3189 | 26 | 0 |
| `app/domains/vnstock/` | caution | 2476 | 8 | 0 |
| `app/alembic/versions/` | caution | 2876 | 46 | 12 |

11 of these units have no port on purpose (11 blocked, 0 kept in the original), so 29 units are left to port:

- `app/domains/vnstock/presentation/`: blocked, `fastapi` has no Rust equivalent
- `app/domains/fundamental/presentation/`: blocked, `fastapi` has no Rust equivalent
- `app/domains/simulation/presentation/`: blocked, `fastapi` has no Rust equivalent
- `app/api/`: blocked, `fastapi` has no Rust equivalent
- `app/domains/dnse/presentation/`: blocked, `fastapi` has no Rust equivalent
- `app/domains/iboard/presentation/`: blocked, `fastapi` has no Rust equivalent
- `app/domains/identity/presentation/`: blocked, `fastapi` has no Rust equivalent
- `app/domains/market_data/presentation/`: blocked, `fastapi` has no Rust equivalent
- `app/`: blocked, `fastapi` has no Rust equivalent; `starlette` has no Rust equivalent
- `app/domains/quant/presentation/`: blocked, `fastapi` has no Rust equivalent
- `app/domains/iboard/application/`: blocked, `fastapi` has no Rust equivalent

Regenerate with `rust-anything map --write`. Commit this file: when the original changes upstream, the next map marks every port whose recording it outdated.
