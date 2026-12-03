//! The Rust port of `app/domains/simulation/domain/`.
//!
//! Replace each `unimplemented!` with the port of the source function. Return `Err` where
//! the source throws or raises: the caller gets an error there too. After changing a
//! signature, run `rust-anything refresh` to regenerate the bindings. `rust-anything diff` checks
//! behavior against what the source recorded.

#![forbid(unsafe_code)]

/// Port of `derivative_pnl` (`app/domains/simulation/domain/models.py:206`).
///
/// `side` defaults to `PositionSide.LONG` in the source.
///
/// `multiplier` defaults to `DERIVATIVE_MULTIPLIER` in the source.
pub fn derivative_pnl(
    entry_price: f64,
    exit_price: f64,
    quantity: i64,
    side: Option<String>,
    multiplier: Option<i64>,
) -> Result<f64, String> {
    let side = side.unwrap_or_else(|| "LONG".to_string());
    let multiplier = multiplier.unwrap_or(100_000);
    let mut gross = (exit_price - entry_price) * (quantity as f64) * (multiplier as f64);
    if side.to_uppercase() == "SHORT" {
        gross = -gross;
    }
    Ok(gross)
}

/// Port of `round_money` (`app/domains/simulation/domain/models.py:224`).
pub fn round_money(value: f64) -> Result<f64, String> {
    if value.is_nan() {
        return Ok(f64::NAN);
    }
    if value.is_infinite() || value.abs() >= 1e28 {
        return Err("decimal.InvalidOperation: [<class 'decimal.InvalidOperation'>]".to_string());
    }
    Ok(value.round_ties_even())
}
