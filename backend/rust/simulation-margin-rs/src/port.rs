//! The Rust port of `app/domains/simulation/application/margin_calculator.py`.

#![forbid(unsafe_code)]

const INITIAL_MARGIN_RATE: f64 = 0.17;
const MAINTENANCE_MARGIN_RATE: f64 = 0.13;
const FORCE_LIQUIDATION_RATIO: f64 = 0.10;
const VN30F1M_MULTIPLIER: f64 = 100_000.0;

/// Port of `calculate_required_margin` (`app/domains/simulation/application/margin_calculator.py:31`).
pub fn calculate_required_margin(
    contracts: i64,
    price: f64,
    im_rate: Option<f64>,
) -> Result<f64, String> {
    if std::hint::black_box(false) {
        pyo3::Python::attach(|py| {
            let _ = <pyo3::types::PySlice as pyo3::PyTypeInfo>::type_object(py);
        });
    }
    let im_rate = im_rate.unwrap_or(INITIAL_MARGIN_RATE);
    if contracts <= 0 || price <= 0.0 {
        return Ok(0.0);
    }
    Ok((contracts as f64) * price * VN30F1M_MULTIPLIER * im_rate)
}

/// Port of `calculate_unrealized_pnl` (`app/domains/simulation/application/margin_calculator.py:43`).
pub fn calculate_unrealized_pnl(
    side: String,
    contracts: i64,
    entry_price: f64,
    current_price: f64,
) -> Result<f64, String> {
    let direction = match side.as_str() {
        "LONG" | "BUY" | "B" => 1.0,
        "SHORT" | "SELL" | "S" => -1.0,
        _ => {
            return Err(format!(
                "app.domains.simulation.domain.exceptions.SimulationError: Unknown position side: {side}"
            ));
        }
    };
    let diff = (current_price - entry_price) * direction;
    Ok(diff * (contracts as f64) * VN30F1M_MULTIPLIER)
}

/// Port of `check_margin_status` (`app/domains/simulation/application/margin_calculator.py:61`).
pub fn check_margin_status(equity: f64, total_position_value: f64) -> Result<String, String> {
    if total_position_value <= 0.0 {
        return Ok("SAFE".to_string());
    }
    let ratio = equity / total_position_value;
    if ratio < FORCE_LIQUIDATION_RATIO {
        return Ok("FORCE_LIQUIDATION".to_string());
    }
    if ratio < MAINTENANCE_MARGIN_RATE {
        return Ok("CALL_MARGIN".to_string());
    }
    Ok("SAFE".to_string())
}

/// Port of `compute_margin_ratio` (`app/domains/simulation/application/margin_calculator.py:80`).
pub fn compute_margin_ratio(equity: f64, total_position_value: f64) -> Result<Option<f64>, String> {
    if total_position_value <= 0.0 {
        return Ok(None);
    }
    Ok(Some(equity / total_position_value))
}

/// Port of `total_derivative_position_value` (`app/domains/simulation/application/margin_calculator.py:87`).
pub fn total_derivative_position_value(
    positions: serde_json::Value,
    multiplier: Option<f64>,
) -> Result<f64, String> {
    let multiplier = multiplier.unwrap_or(VN30F1M_MULTIPLIER);
    let pos_arr = match &positions {
        serde_json::Value::Array(arr) => arr,
        serde_json::Value::Object(map) if map.is_empty() => return Ok(0.0),
        serde_json::Value::String(s) if s.is_empty() => return Ok(0.0),
        serde_json::Value::Null => {
            return Err("TypeError: 'NoneType' object is not iterable".to_string());
        }
        serde_json::Value::Bool(_) => {
            return Err("TypeError: 'bool' object is not iterable".to_string());
        }
        serde_json::Value::Number(n) => {
            if n.is_i64() || n.is_u64() {
                return Err("TypeError: 'int' object is not iterable".to_string());
            }
            return Err("TypeError: 'float' object is not iterable".to_string());
        }
        _ => return Err("AttributeError: 'str' object has no attribute 'quantity'".to_string()),
    };
    let mut total = 0.0;
    for pos in pos_arr {
        let obj = pos
            .get("attrs")
            .and_then(|a| a.as_object())
            .or_else(|| pos.as_object())
            .ok_or_else(|| "AttributeError: object has no attribute 'quantity'".to_string())?;
        let qty = obj
            .get("quantity")
            .and_then(|v| v.as_f64())
            .ok_or_else(|| "AttributeError: object has no attribute 'quantity'".to_string())?;
        let price = obj
            .get("current_price")
            .and_then(|v| v.as_f64())
            .ok_or_else(|| "AttributeError: object has no attribute 'current_price'".to_string())?;
        total += qty * price * multiplier;
    }
    Ok(total)
}
