# Wave 0 Domain Units Research (`iboard/domain`, `simulation/domain`)

## `app/domains/iboard/domain/policy.py`
- Exported functions: `safe_num`, `classify_price_status`, `build_order_book_levels`, `parse_live_price_block`, `parse_eod_price_block`, `make_stock_row`, `compute_market_breadth`.
- DTOs returned: `OrderBookLevel`, `IBoardStockRow`, `IBoardIndexBreadth` (`DNSEIndexBreadth` alias).
- Traps:
  - Price scaling (`0.001` only when `not is_derivatives and (raw_close >= 1000 or raw_ref >= 1000)`).
  - `round(..., 2)` / `round(..., 1)` uses Python banker's rounding (`round_ties_even()`).
  - `parse_live_price_block`: when `total_ba == 0`, `buy_r = 0`, `sell_r = 100`. In `parse_eod_price_block`: when either `buy_volume` or `sell_volume` is 0/None, both `buy_r` and `sell_r` are `0`.
  - `compute_market_breadth`: `is_hnx` (1.10 / 0.90) vs default (1.07 / 0.93); skips `pre_p <= 0`.

## `app/domains/simulation/domain/`
- Exported symbols: `SimulationError`, `Portfolio`, `Order`, `Position`, `Trade`, `derivative_pnl`, `round_money`, `SettlementStatus`, `SettlementService`, `VietnamHolidayCalendar`.
- Traps:
  - `round_money` uses `Decimal(str(value)).quantize(Decimal("1"))` (`ROUND_HALF_EVEN`), raises `InvalidOperation` on `NaN`/`Inf`.
  - `derivative_pnl` uses raw `f64` arithmetic; `side.upper() == "SHORT"` else `LONG`.
  - `evaluate_settlement_status` checks `asset_type.upper() in ("FUTURES", "DERIVATIVE")` (singular), otherwise T+2 at `13:00` `VN_TZ`.
  - `VIETNAM_SPECIAL_HOLIDAYS` covers 2025–2029.
