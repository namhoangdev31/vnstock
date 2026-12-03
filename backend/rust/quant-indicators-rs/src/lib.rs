//! Python bindings for `app/domains/quant/domain/indicators.py`: generated from the signatures in `port.rs` by rust-anything.
//! Regenerate with `rust-anything refresh` after changing them.

#![allow(clippy::too_many_arguments)]

use pyo3::prelude::*;

pub mod js;
pub mod port;
pub mod pyconv;
pub mod pynum;

#[allow(unused_imports)]
use pynum::Num;

fn error(message: String) -> PyErr {
    use pyo3::exceptions as e;
    /// `Err("Kind: text")` for a `Kind` the match below does not know: a built-in exception's name or
    /// `package.module.Class`, called with the text. None when it names no `Exception` subclass or the
    /// class cannot be made from the text alone (its constructor takes more arguments).
    fn named_error(kind: &str, text: &str) -> Option<PyErr> {
        Python::attach(|py| {
            // Each dotted part must be a Python identifier, by Python's own rules (`str.isidentifier`).
            let identifier = |part: &str| {
                pyo3::types::PyString::new(py, part)
                    .call_method0("isidentifier")
                    .and_then(|ok| ok.extract::<bool>())
                    .unwrap_or(false)
            };
            if !kind.split('.').all(identifier) {
                return None;
            }
            let (module, name) = kind.rsplit_once('.').unwrap_or(("builtins", kind));
            let class = py.import(module).ok()?.getattr(name).ok()?;
            let class = class.cast_into::<pyo3::types::PyType>().ok()?;
            if !class
                .is_subclass_of::<pyo3::exceptions::PyException>()
                .ok()?
            {
                return None;
            }
            let value = class.call1((text,)).ok()?;
            if !value.is_instance(&class).ok()? {
                return None;
            }
            Some(PyErr::from_value(value))
        })
    }
    let (kind, text) = message.split_once(": ").unwrap_or(("", message.as_str()));
    let text = text.to_string();
    match kind {
        "TypeError" => e::PyTypeError::new_err(text),
        "KeyError" => e::PyKeyError::new_err(text),
        "IndexError" => e::PyIndexError::new_err(text),
        "OverflowError" => e::PyOverflowError::new_err(text),
        "ZeroDivisionError" => e::PyZeroDivisionError::new_err(text),
        "AttributeError" => e::PyAttributeError::new_err(text),
        "RuntimeError" => e::PyRuntimeError::new_err(text),
        "NotImplementedError" => e::PyNotImplementedError::new_err(text),
        "LookupError" => e::PyLookupError::new_err(text),
        "ArithmeticError" => e::PyArithmeticError::new_err(text),
        "UnicodeError" => e::PyUnicodeError::new_err(text),
        "ValueError" => e::PyValueError::new_err(text),
        _ => named_error(kind, &text).unwrap_or_else(|| e::PyValueError::new_err(message)),
    }
}

fn compute_rsi_inner(closes: Vec<f64>, period: i64) -> Result<Option<f64>, String> {
    let out = port::compute_rsi(closes, period)?;
    Ok(out)
}

/// `compute_rsi`.
#[pyfunction]
#[pyo3(name = "compute_rsi", signature = (closes, period=14))]
fn compute_rsi(closes: Vec<f64>, period: i64) -> PyResult<Option<f64>> {
    compute_rsi_inner(closes, period).map_err(error)
}

fn compute_macd_inner(
    closes: Vec<f64>,
    fast: i64,
    slow: i64,
    signal: i64,
) -> Result<serde_json::Value, String> {
    let out = port::compute_macd(closes, fast, slow, signal)?;
    Ok(out)
}

/// `compute_macd`.
#[pyfunction]
#[pyo3(name = "compute_macd", signature = (closes, fast=12, slow=26, signal=9))]
fn compute_macd(
    py: Python<'_>,
    closes: Vec<f64>,
    fast: i64,
    slow: i64,
    signal: i64,
) -> PyResult<Py<PyAny>> {
    compute_macd_inner(closes, fast, slow, signal)
        .map_err(error)
        .and_then(|v| crate::pyconv::ToPy::to_py(&v, py))
}

fn compute_bollinger_bands_inner(
    closes: Vec<f64>,
    period: i64,
    num_std: f64,
) -> Result<serde_json::Value, String> {
    let out = port::compute_bollinger_bands(closes, period, num_std)?;
    Ok(out)
}

/// `compute_bollinger_bands`.
#[pyfunction]
#[pyo3(name = "compute_bollinger_bands", signature = (closes, period=20, num_std=2.0))]
fn compute_bollinger_bands(
    py: Python<'_>,
    closes: Vec<f64>,
    period: i64,
    num_std: f64,
) -> PyResult<Py<PyAny>> {
    compute_bollinger_bands_inner(closes, period, num_std)
        .map_err(error)
        .and_then(|v| crate::pyconv::ToPy::to_py(&v, py))
}

fn compute_atr_inner(
    highs: Vec<f64>,
    lows: Vec<f64>,
    closes: Vec<f64>,
    period: i64,
) -> Result<Option<f64>, String> {
    let out = port::compute_atr(highs, lows, closes, period)?;
    Ok(out)
}

/// `compute_atr`.
#[pyfunction]
#[pyo3(name = "compute_atr", signature = (highs, lows, closes, period=14))]
fn compute_atr(
    highs: Vec<f64>,
    lows: Vec<f64>,
    closes: Vec<f64>,
    period: i64,
) -> PyResult<Option<f64>> {
    compute_atr_inner(highs, lows, closes, period).map_err(error)
}

fn compute_vwap_inner(prices: Vec<f64>, volumes: Vec<f64>) -> Result<Option<f64>, String> {
    let out = port::compute_vwap(prices, volumes)?;
    Ok(out)
}

/// `compute_vwap`.
#[pyfunction]
#[pyo3(name = "compute_vwap", signature = (prices, volumes))]
fn compute_vwap(prices: Vec<f64>, volumes: Vec<f64>) -> PyResult<Option<f64>> {
    compute_vwap_inner(prices, volumes).map_err(error)
}

fn compute_parkinson_volatility_inner(
    highs: Vec<f64>,
    lows: Vec<f64>,
    trading_days: i64,
) -> Result<f64, String> {
    let out = port::compute_parkinson_volatility(highs, lows, trading_days)?;
    Ok(out)
}

/// `compute_parkinson_volatility`.
#[pyfunction]
#[pyo3(name = "compute_parkinson_volatility", signature = (highs, lows, trading_days=252))]
fn compute_parkinson_volatility(
    highs: Vec<f64>,
    lows: Vec<f64>,
    trading_days: i64,
) -> PyResult<f64> {
    compute_parkinson_volatility_inner(highs, lows, trading_days).map_err(error)
}

fn compute_historical_volatility_inner(closes: Vec<f64>, trading_days: i64) -> Result<f64, String> {
    let out = port::compute_historical_volatility(closes, trading_days)?;
    Ok(out)
}

/// `compute_historical_volatility`.
#[pyfunction]
#[pyo3(name = "compute_historical_volatility", signature = (closes, trading_days=252))]
fn compute_historical_volatility(closes: Vec<f64>, trading_days: i64) -> PyResult<f64> {
    compute_historical_volatility_inner(closes, trading_days).map_err(error)
}

fn compute_camarilla_pivots_inner(
    high: f64,
    low: f64,
    close: f64,
) -> Result<serde_json::Value, String> {
    let out = port::compute_camarilla_pivots(high, low, close)?;
    Ok(out)
}

/// `compute_camarilla_pivots`.
#[pyfunction]
#[pyo3(name = "compute_camarilla_pivots", signature = (high, low, close))]
fn compute_camarilla_pivots(
    py: Python<'_>,
    high: f64,
    low: f64,
    close: f64,
) -> PyResult<Py<PyAny>> {
    compute_camarilla_pivots_inner(high, low, close)
        .map_err(error)
        .and_then(|v| crate::pyconv::ToPy::to_py(&v, py))
}

fn compute_zscore_inner(value: f64, mean_val: f64, std: f64) -> Result<f64, String> {
    let out = port::compute_zscore(value, mean_val, std)?;
    Ok(out)
}

/// `compute_zscore`.
#[pyfunction]
#[pyo3(name = "compute_zscore", signature = (value, mean_val, std))]
fn compute_zscore(value: f64, mean_val: f64, std: f64) -> PyResult<f64> {
    compute_zscore_inner(value, mean_val, std).map_err(error)
}

fn compute_rsi_smooth_inner(closes: Vec<f64>, period: i64) -> Result<Option<f64>, String> {
    let out = port::compute_rsi_smooth(closes, period)?;
    Ok(out)
}

/// `compute_rsi_smooth`.
#[pyfunction]
#[pyo3(name = "compute_rsi_smooth", signature = (closes, period=14))]
fn compute_rsi_smooth(closes: Vec<f64>, period: i64) -> PyResult<Option<f64>> {
    compute_rsi_smooth_inner(closes, period).map_err(error)
}

fn detect_market_regime_inner(
    closes: Vec<f64>,
    highs: Option<Bound<'_, PyAny>>,
    lows: Option<Bound<'_, PyAny>>,
    window: i64,
) -> Result<String, String> {
    let highs: serde_json::Value = match highs {
        Some(v) => crate::pyconv::FromPy::from_py(&v)?,
        None => serde_json::Value::Null,
    };
    let lows: serde_json::Value = match lows {
        Some(v) => crate::pyconv::FromPy::from_py(&v)?,
        None => serde_json::Value::Null,
    };
    let out = port::detect_market_regime(closes, highs, lows, window)?;
    Ok(out)
}

/// `detect_market_regime`.
#[pyfunction]
#[pyo3(name = "detect_market_regime", signature = (closes, highs=None, lows=None, window=14))]
fn detect_market_regime(
    closes: Vec<f64>,
    highs: Option<Bound<'_, PyAny>>,
    lows: Option<Bound<'_, PyAny>>,
    window: i64,
) -> PyResult<String> {
    detect_market_regime_inner(closes, highs, lows, window).map_err(error)
}

fn compute_sma_inner(values: Bound<'_, PyAny>, period: i64) -> Result<Option<f64>, String> {
    let values: Vec<serde_json::Value> = crate::pyconv::FromPy::from_py(&values)?;
    let out = port::compute_sma(values, period)?;
    Ok(out)
}

/// `compute_sma`.
#[pyfunction]
#[pyo3(name = "compute_sma", signature = (values, period=20))]
fn compute_sma(values: Bound<'_, PyAny>, period: i64) -> PyResult<Option<f64>> {
    compute_sma_inner(values, period).map_err(error)
}

fn compute_roc_inner(closes: Vec<f64>, period: i64) -> Result<f64, String> {
    let out = port::compute_roc(closes, period)?;
    Ok(out)
}

/// `compute_roc`.
#[pyfunction]
#[pyo3(name = "compute_roc", signature = (closes, period=10))]
fn compute_roc(closes: Vec<f64>, period: i64) -> PyResult<f64> {
    compute_roc_inner(closes, period).map_err(error)
}

fn compute_linear_regression_slope_inner(values: Vec<f64>, window: i64) -> Result<f64, String> {
    let out = port::compute_linear_regression_slope(values, window)?;
    Ok(out)
}

/// `compute_linear_regression_slope`.
#[pyfunction]
#[pyo3(name = "compute_linear_regression_slope", signature = (values, window=10))]
fn compute_linear_regression_slope(values: Vec<f64>, window: i64) -> PyResult<f64> {
    compute_linear_regression_slope_inner(values, window).map_err(error)
}

fn compute_adaptive_zscore_inner(value: f64, series: Vec<f64>, window: i64) -> Result<f64, String> {
    let out = port::compute_adaptive_zscore(value, series, window)?;
    Ok(out)
}

/// `compute_adaptive_zscore`.
#[pyfunction]
#[pyo3(name = "compute_adaptive_zscore", signature = (value, series, window=60))]
fn compute_adaptive_zscore(value: f64, series: Vec<f64>, window: i64) -> PyResult<f64> {
    compute_adaptive_zscore_inner(value, series, window).map_err(error)
}

fn compute_entropy_inner(distribution: Vec<f64>) -> Result<f64, String> {
    let out = port::compute_entropy(distribution)?;
    Ok(out)
}

/// `compute_entropy`.
#[pyfunction]
#[pyo3(name = "compute_entropy", signature = (distribution))]
fn compute_entropy(distribution: Vec<f64>) -> PyResult<f64> {
    compute_entropy_inner(distribution).map_err(error)
}

fn compute_exponential_smoothing_inner(values: Vec<f64>, alpha: f64) -> Result<Vec<f64>, String> {
    let out = port::compute_exponential_smoothing(values, alpha)?;
    Ok(out)
}

/// `compute_exponential_smoothing`.
#[pyfunction]
#[pyo3(name = "compute_exponential_smoothing", signature = (values, alpha=0.3))]
fn compute_exponential_smoothing(values: Vec<f64>, alpha: f64) -> PyResult<Vec<f64>> {
    compute_exponential_smoothing_inner(values, alpha).map_err(error)
}

fn compute_linear_regression_slope_v2_inner(
    values: Vec<f64>,
    window: i64,
) -> Result<serde_json::Value, String> {
    let out = port::compute_linear_regression_slope_v2(values, window)?;
    Ok(out)
}

/// `compute_linear_regression_slope_v2`.
#[pyfunction]
#[pyo3(name = "compute_linear_regression_slope_v2", signature = (values, window=10))]
fn compute_linear_regression_slope_v2(
    py: Python<'_>,
    values: Vec<f64>,
    window: i64,
) -> PyResult<Py<PyAny>> {
    compute_linear_regression_slope_v2_inner(values, window)
        .map_err(error)
        .and_then(|v| crate::pyconv::ToPy::to_py(&v, py))
}

fn normalize_flow_robust_inner(
    current_val: f64,
    history_vals: Vec<f64>,
    fallback_scale: f64,
) -> Result<f64, String> {
    let out = port::normalize_flow_robust(current_val, history_vals, fallback_scale)?;
    Ok(out)
}

/// `normalize_flow_robust`.
#[pyfunction]
#[pyo3(name = "normalize_flow_robust", signature = (current_val, history_vals, fallback_scale=1000000000.0))]
fn normalize_flow_robust(
    current_val: f64,
    history_vals: Vec<f64>,
    fallback_scale: f64,
) -> PyResult<f64> {
    normalize_flow_robust_inner(current_val, history_vals, fallback_scale).map_err(error)
}

fn compute_historical_volatility_v2_inner(
    closes: Vec<f64>,
    trading_days: i64,
) -> Result<serde_json::Value, String> {
    let out = port::compute_historical_volatility_v2(closes, trading_days)?;
    Ok(out)
}

/// `compute_historical_volatility_v2`.
#[pyfunction]
#[pyo3(name = "compute_historical_volatility_v2", signature = (closes, trading_days=252))]
fn compute_historical_volatility_v2(
    py: Python<'_>,
    closes: Vec<f64>,
    trading_days: i64,
) -> PyResult<Py<PyAny>> {
    compute_historical_volatility_v2_inner(closes, trading_days)
        .map_err(error)
        .and_then(|v| crate::pyconv::ToPy::to_py(&v, py))
}

fn detect_support_resistance_inner(
    closes: Vec<f64>,
    order: i64,
    n_levels: i64,
) -> Result<serde_json::Value, String> {
    let out = port::detect_support_resistance(closes, order, n_levels)?;
    Ok(out)
}

/// `detect_support_resistance`.
#[pyfunction]
#[pyo3(name = "detect_support_resistance", signature = (closes, order=5, n_levels=3))]
fn detect_support_resistance(
    py: Python<'_>,
    closes: Vec<f64>,
    order: i64,
    n_levels: i64,
) -> PyResult<Py<PyAny>> {
    detect_support_resistance_inner(closes, order, n_levels)
        .map_err(error)
        .and_then(|v| crate::pyconv::ToPy::to_py(&v, py))
}

fn detect_market_regime_gmm_inner(
    closes: Vec<f64>,
    window: i64,
    n_regimes: i64,
) -> Result<serde_json::Value, String> {
    let out = port::detect_market_regime_gmm(closes, window, n_regimes)?;
    Ok(out)
}

/// `detect_market_regime_gmm`.
#[pyfunction]
#[pyo3(name = "detect_market_regime_gmm", signature = (closes, window=60, n_regimes=3))]
fn detect_market_regime_gmm(
    py: Python<'_>,
    closes: Vec<f64>,
    window: i64,
    n_regimes: i64,
) -> PyResult<Py<PyAny>> {
    detect_market_regime_gmm_inner(closes, window, n_regimes)
        .map_err(error)
        .and_then(|v| crate::pyconv::ToPy::to_py(&v, py))
}

fn compute_adf_stationarity_inner(
    basis_series: Vec<f64>,
    significance_level: f64,
    min_observations: i64,
) -> Result<serde_json::Value, String> {
    let out = port::compute_adf_stationarity(basis_series, significance_level, min_observations)?;
    Ok(out)
}

/// `compute_adf_stationarity`.
#[pyfunction]
#[pyo3(name = "compute_adf_stationarity", signature = (basis_series, significance_level=0.05, min_observations=20))]
fn compute_adf_stationarity(
    py: Python<'_>,
    basis_series: Vec<f64>,
    significance_level: f64,
    min_observations: i64,
) -> PyResult<Py<PyAny>> {
    compute_adf_stationarity_inner(basis_series, significance_level, min_observations)
        .map_err(error)
        .and_then(|v| crate::pyconv::ToPy::to_py(&v, py))
}

fn compute_garch_volatility_inner(
    returns: Vec<f64>,
    trading_days: i64,
    min_observations: i64,
) -> Result<serde_json::Value, String> {
    let out = port::compute_garch_volatility(returns, trading_days, min_observations)?;
    Ok(out)
}

/// `compute_garch_volatility`.
#[pyfunction]
#[pyo3(name = "compute_garch_volatility", signature = (returns, trading_days=252, min_observations=30))]
fn compute_garch_volatility(
    py: Python<'_>,
    returns: Vec<f64>,
    trading_days: i64,
    min_observations: i64,
) -> PyResult<Py<PyAny>> {
    compute_garch_volatility_inner(returns, trading_days, min_observations)
        .map_err(error)
        .and_then(|v| crate::pyconv::ToPy::to_py(&v, py))
}

fn compute_basis_zscore_scipy_inner(
    futures_price: f64,
    spot_index_price: f64,
    historical_basis: Option<Bound<'_, PyAny>>,
) -> Result<serde_json::Value, String> {
    let historical_basis: serde_json::Value = match historical_basis {
        Some(v) => crate::pyconv::FromPy::from_py(&v)?,
        None => serde_json::Value::Null,
    };
    let out = port::compute_basis_zscore_scipy(futures_price, spot_index_price, historical_basis)?;
    Ok(out)
}

/// `compute_basis_zscore_scipy`.
#[pyfunction]
#[pyo3(name = "compute_basis_zscore_scipy", signature = (futures_price, spot_index_price, historical_basis=None))]
fn compute_basis_zscore_scipy(
    py: Python<'_>,
    futures_price: f64,
    spot_index_price: f64,
    historical_basis: Option<Bound<'_, PyAny>>,
) -> PyResult<Py<PyAny>> {
    compute_basis_zscore_scipy_inner(futures_price, spot_index_price, historical_basis)
        .map_err(error)
        .and_then(|v| crate::pyconv::ToPy::to_py(&v, py))
}

fn simulate_t1_qmc_sobol_inner(
    current_price: f64,
    conditional_vol: f64,
    drift: f64,
    degrees_of_freedom: f64,
    n_paths: i64,
    price_limit_pct: f64,
) -> Result<serde_json::Value, String> {
    let out = port::simulate_t1_qmc_sobol(
        current_price,
        conditional_vol,
        drift,
        degrees_of_freedom,
        n_paths,
        price_limit_pct,
    )?;
    Ok(out)
}

/// `simulate_t1_qmc_sobol`.
#[pyfunction]
#[pyo3(name = "simulate_t1_qmc_sobol", signature = (current_price, conditional_vol, drift=0.0, degrees_of_freedom=6.0, n_paths=1024, price_limit_pct=0.07))]
fn simulate_t1_qmc_sobol(
    py: Python<'_>,
    current_price: f64,
    conditional_vol: f64,
    drift: f64,
    degrees_of_freedom: f64,
    n_paths: i64,
    price_limit_pct: f64,
) -> PyResult<Py<PyAny>> {
    simulate_t1_qmc_sobol_inner(
        current_price,
        conditional_vol,
        drift,
        degrees_of_freedom,
        n_paths,
        price_limit_pct,
    )
    .map_err(error)
    .and_then(|v| crate::pyconv::ToPy::to_py(&v, py))
}

fn predict_atc_lgbm_inner(
    current_price: f64,
    basis_zscore: f64,
    order_imbalance: f64,
    fii_net_flow: f64,
    vwap_diff: f64,
    volatility: f64,
    price_limit_pct: f64,
) -> Result<serde_json::Value, String> {
    let out = port::predict_atc_lgbm(
        current_price,
        basis_zscore,
        order_imbalance,
        fii_net_flow,
        vwap_diff,
        volatility,
        price_limit_pct,
    )?;
    Ok(out)
}

/// `predict_atc_lgbm`.
#[pyfunction]
#[pyo3(name = "predict_atc_lgbm", signature = (current_price, basis_zscore, order_imbalance=0.0, fii_net_flow=0.0, vwap_diff=0.0, volatility=0.15, price_limit_pct=0.07))]
fn predict_atc_lgbm(
    py: Python<'_>,
    current_price: f64,
    basis_zscore: f64,
    order_imbalance: f64,
    fii_net_flow: f64,
    vwap_diff: f64,
    volatility: f64,
    price_limit_pct: f64,
) -> PyResult<Py<PyAny>> {
    predict_atc_lgbm_inner(
        current_price,
        basis_zscore,
        order_imbalance,
        fii_net_flow,
        vwap_diff,
        volatility,
        price_limit_pct,
    )
    .map_err(error)
    .and_then(|v| crate::pyconv::ToPy::to_py(&v, py))
}

fn simulate_monte_carlo_scipy_inner(
    current_price: f64,
    volatility: f64,
    n_simulations: i64,
    seed: i64,
    n_steps: i64,
) -> Result<serde_json::Value, String> {
    let out =
        port::simulate_monte_carlo_scipy(current_price, volatility, n_simulations, seed, n_steps)?;
    Ok(out)
}

/// `simulate_monte_carlo_scipy`.
#[pyfunction]
#[pyo3(name = "simulate_monte_carlo_scipy", signature = (current_price, volatility, n_simulations=1000, seed=42, n_steps=8))]
fn simulate_monte_carlo_scipy(
    py: Python<'_>,
    current_price: f64,
    volatility: f64,
    n_simulations: i64,
    seed: i64,
    n_steps: i64,
) -> PyResult<Py<PyAny>> {
    simulate_monte_carlo_scipy_inner(current_price, volatility, n_simulations, seed, n_steps)
        .map_err(error)
        .and_then(|v| crate::pyconv::ToPy::to_py(&v, py))
}

fn compute_t2_pressure_scipy_inner(
    daily_volumes: Vec<f64>,
    baseline_ma_window: i64,
) -> Result<serde_json::Value, String> {
    let out = port::compute_t2_pressure_scipy(daily_volumes, baseline_ma_window)?;
    Ok(out)
}

/// `compute_t2_pressure_scipy`.
#[pyfunction]
#[pyo3(name = "compute_t2_pressure_scipy", signature = (daily_volumes, baseline_ma_window=20))]
fn compute_t2_pressure_scipy(
    py: Python<'_>,
    daily_volumes: Vec<f64>,
    baseline_ma_window: i64,
) -> PyResult<Py<PyAny>> {
    compute_t2_pressure_scipy_inner(daily_volumes, baseline_ma_window)
        .map_err(error)
        .and_then(|v| crate::pyconv::ToPy::to_py(&v, py))
}

fn compute_engine_correlation_inner(
    e1_history: Vec<f64>,
    e2_history: Vec<f64>,
    e3_history: Vec<f64>,
) -> Result<serde_json::Value, String> {
    let out = port::compute_engine_correlation(e1_history, e2_history, e3_history)?;
    Ok(out)
}

/// `compute_engine_correlation`.
#[pyfunction]
#[pyo3(name = "compute_engine_correlation", signature = (e1_history, e2_history, e3_history))]
fn compute_engine_correlation(
    py: Python<'_>,
    e1_history: Vec<f64>,
    e2_history: Vec<f64>,
    e3_history: Vec<f64>,
) -> PyResult<Py<PyAny>> {
    compute_engine_correlation_inner(e1_history, e2_history, e3_history)
        .map_err(error)
        .and_then(|v| crate::pyconv::ToPy::to_py(&v, py))
}

fn optimize_engine_weights_from_errors_inner(
    e1_errors: Vec<f64>,
    e2_errors: Vec<f64>,
    e3_errors: Vec<f64>,
    decay: f64,
) -> Result<serde_json::Value, String> {
    let out = port::optimize_engine_weights_from_errors(e1_errors, e2_errors, e3_errors, decay)?;
    Ok(out)
}

/// `optimize_engine_weights_from_errors`.
#[pyfunction]
#[pyo3(name = "optimize_engine_weights_from_errors", signature = (e1_errors, e2_errors, e3_errors, decay=0.95))]
fn optimize_engine_weights_from_errors(
    py: Python<'_>,
    e1_errors: Vec<f64>,
    e2_errors: Vec<f64>,
    e3_errors: Vec<f64>,
    decay: f64,
) -> PyResult<Py<PyAny>> {
    optimize_engine_weights_from_errors_inner(e1_errors, e2_errors, e3_errors, decay)
        .map_err(error)
        .and_then(|v| crate::pyconv::ToPy::to_py(&v, py))
}

#[pymodule]
#[pyo3(name = "_native")]
fn native_module(m: &Bound<'_, PyModule>) -> PyResult<()> {
    m.add_function(wrap_pyfunction!(compute_rsi, m)?)?;
    m.add_function(wrap_pyfunction!(compute_macd, m)?)?;
    m.add_function(wrap_pyfunction!(compute_bollinger_bands, m)?)?;
    m.add_function(wrap_pyfunction!(compute_atr, m)?)?;
    m.add_function(wrap_pyfunction!(compute_vwap, m)?)?;
    m.add_function(wrap_pyfunction!(compute_parkinson_volatility, m)?)?;
    m.add_function(wrap_pyfunction!(compute_historical_volatility, m)?)?;
    m.add_function(wrap_pyfunction!(compute_camarilla_pivots, m)?)?;
    m.add_function(wrap_pyfunction!(compute_zscore, m)?)?;
    m.add_function(wrap_pyfunction!(compute_rsi_smooth, m)?)?;
    m.add_function(wrap_pyfunction!(detect_market_regime, m)?)?;
    m.add_function(wrap_pyfunction!(compute_sma, m)?)?;
    m.add_function(wrap_pyfunction!(compute_roc, m)?)?;
    m.add_function(wrap_pyfunction!(compute_linear_regression_slope, m)?)?;
    m.add_function(wrap_pyfunction!(compute_adaptive_zscore, m)?)?;
    m.add_function(wrap_pyfunction!(compute_entropy, m)?)?;
    m.add_function(wrap_pyfunction!(compute_exponential_smoothing, m)?)?;
    m.add_function(wrap_pyfunction!(compute_linear_regression_slope_v2, m)?)?;
    m.add_function(wrap_pyfunction!(normalize_flow_robust, m)?)?;
    m.add_function(wrap_pyfunction!(compute_historical_volatility_v2, m)?)?;
    m.add_function(wrap_pyfunction!(detect_support_resistance, m)?)?;
    m.add_function(wrap_pyfunction!(detect_market_regime_gmm, m)?)?;
    m.add_function(wrap_pyfunction!(compute_adf_stationarity, m)?)?;
    m.add_function(wrap_pyfunction!(compute_garch_volatility, m)?)?;
    m.add_function(wrap_pyfunction!(compute_basis_zscore_scipy, m)?)?;
    m.add_function(wrap_pyfunction!(simulate_t1_qmc_sobol, m)?)?;
    m.add_function(wrap_pyfunction!(predict_atc_lgbm, m)?)?;
    m.add_function(wrap_pyfunction!(simulate_monte_carlo_scipy, m)?)?;
    m.add_function(wrap_pyfunction!(compute_t2_pressure_scipy, m)?)?;
    m.add_function(wrap_pyfunction!(compute_engine_correlation, m)?)?;
    m.add_function(wrap_pyfunction!(optimize_engine_weights_from_errors, m)?)?;
    Ok(())
}
