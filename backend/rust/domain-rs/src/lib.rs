//! Python bindings for `app/domains/iboard/domain/`: generated from the signatures in `port.rs` by rust-anything.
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

fn safe_num_inner(v: Bound<'_, PyAny>) -> Result<f64, String> {
    let v: serde_json::Value = crate::pyconv::FromPy::from_py(&v)?;
    let out = port::safe_num(v)?;
    Ok(out)
}

/// `safe_num`.
#[pyfunction]
#[pyo3(name = "safe_num", signature = (v))]
fn safe_num(v: Bound<'_, PyAny>) -> PyResult<f64> {
    safe_num_inner(v).map_err(error)
}

fn classify_price_status_inner(
    last: f64,
    ceil_p: f64,
    flr_p: f64,
    chg: f64,
) -> Result<String, String> {
    let out = port::classify_price_status(last, ceil_p, flr_p, chg)?;
    Ok(out)
}

/// `classify_price_status`.
#[pyfunction]
#[pyo3(name = "classify_price_status", signature = (last, ceil_p, flr_p, chg))]
fn classify_price_status(last: f64, ceil_p: f64, flr_p: f64, chg: f64) -> PyResult<String> {
    classify_price_status_inner(last, ceil_p, flr_p, chg).map_err(error)
}

fn build_order_book_levels_inner(
    quote_row: Bound<'_, PyAny>,
    side: String,
    scale: Option<f64>,
) -> Result<Vec<serde_json::Value>, String> {
    let quote_row: serde_json::Value = crate::pyconv::FromPy::from_py(&quote_row)?;
    let out = port::build_order_book_levels(quote_row, side, scale)?;
    Ok(out)
}

/// `build_order_book_levels`.
#[pyfunction]
#[pyo3(name = "build_order_book_levels", signature = (quote_row, side, scale=1.0))]
fn build_order_book_levels(
    py: Python<'_>,
    quote_row: Bound<'_, PyAny>,
    side: String,
    scale: Option<f64>,
) -> PyResult<Py<PyAny>> {
    build_order_book_levels_inner(quote_row, side, scale)
        .map_err(error)
        .and_then(|v| crate::pyconv::ToPy::to_py(&v, py))
}

fn parse_live_price_block_inner(
    quote_row: Bound<'_, PyAny>,
    is_derivatives: Option<bool>,
) -> Result<serde_json::Value, String> {
    let quote_row: serde_json::Value = crate::pyconv::FromPy::from_py(&quote_row)?;
    let out = port::parse_live_price_block(quote_row, is_derivatives)?;
    Ok(out)
}

/// `parse_live_price_block`.
#[pyfunction]
#[pyo3(name = "parse_live_price_block", signature = (quote_row, is_derivatives=false))]
fn parse_live_price_block(
    py: Python<'_>,
    quote_row: Bound<'_, PyAny>,
    is_derivatives: Option<bool>,
) -> PyResult<Py<PyAny>> {
    parse_live_price_block_inner(quote_row, is_derivatives)
        .map_err(error)
        .and_then(|v| crate::pyconv::ToPy::to_py(&v, py))
}

fn parse_eod_price_block_inner(
    rows: Bound<'_, PyAny>,
    exchange: Option<String>,
) -> Result<serde_json::Value, String> {
    let rows: serde_json::Value = crate::pyconv::FromPy::from_py(&rows)?;
    let out = port::parse_eod_price_block(rows, exchange)?;
    Ok(out)
}

/// `parse_eod_price_block`.
#[pyfunction]
#[pyo3(name = "parse_eod_price_block", signature = (rows, exchange=String::from("HOSE")))]
fn parse_eod_price_block(
    py: Python<'_>,
    rows: Bound<'_, PyAny>,
    exchange: Option<String>,
) -> PyResult<Py<PyAny>> {
    parse_eod_price_block_inner(rows, exchange)
        .map_err(error)
        .and_then(|v| crate::pyconv::ToPy::to_py(&v, py))
}

fn make_stock_row_inner(
    symbol: String,
    name: String,
    exchange: String,
    blk: Bound<'_, PyAny>,
    sparkline: Vec<f64>,
    category: Option<String>,
    sector: Option<String>,
    expiry_date: Option<String>,
) -> Result<serde_json::Value, String> {
    let blk: serde_json::Value = crate::pyconv::FromPy::from_py(&blk)?;
    let out = port::make_stock_row(
        symbol,
        name,
        exchange,
        blk,
        sparkline,
        category,
        sector,
        expiry_date,
    )?;
    Ok(out)
}

/// `make_stock_row`.
#[pyfunction]
#[pyo3(name = "make_stock_row", signature = (symbol, name, exchange, blk, sparkline, category=String::from("listed"), sector=None, expiry_date=None))]
fn make_stock_row(
    py: Python<'_>,
    symbol: String,
    name: String,
    exchange: String,
    blk: Bound<'_, PyAny>,
    sparkline: Vec<f64>,
    category: Option<String>,
    sector: Option<String>,
    expiry_date: Option<String>,
) -> PyResult<Py<PyAny>> {
    make_stock_row_inner(
        symbol,
        name,
        exchange,
        blk,
        sparkline,
        category,
        sector,
        expiry_date,
    )
    .map_err(error)
    .and_then(|v| crate::pyconv::ToPy::to_py(&v, py))
}

fn compute_market_breadth_inner(
    today_bars: Bound<'_, PyAny>,
    prev_bars: Bound<'_, PyAny>,
    subset: Bound<'_, PyAny>,
    is_hnx: Option<bool>,
) -> Result<serde_json::Value, String> {
    let today_bars: serde_json::Value = crate::pyconv::FromPy::from_py(&today_bars)?;
    let prev_bars: serde_json::Value = crate::pyconv::FromPy::from_py(&prev_bars)?;
    let subset: serde_json::Value = crate::pyconv::FromPy::from_py(&subset)?;
    let out = port::compute_market_breadth(today_bars, prev_bars, subset, is_hnx)?;
    Ok(out)
}

/// `compute_market_breadth`.
#[pyfunction]
#[pyo3(name = "compute_market_breadth", signature = (today_bars, prev_bars, subset, is_hnx=false))]
fn compute_market_breadth(
    py: Python<'_>,
    today_bars: Bound<'_, PyAny>,
    prev_bars: Bound<'_, PyAny>,
    subset: Bound<'_, PyAny>,
    is_hnx: Option<bool>,
) -> PyResult<Py<PyAny>> {
    compute_market_breadth_inner(today_bars, prev_bars, subset, is_hnx)
        .map_err(error)
        .and_then(|v| crate::pyconv::ToPy::to_py(&v, py))
}

#[pymodule]
#[pyo3(name = "_native")]
fn native_module(m: &Bound<'_, PyModule>) -> PyResult<()> {
    m.add_function(wrap_pyfunction!(safe_num, m)?)?;
    m.add_function(wrap_pyfunction!(classify_price_status, m)?)?;
    m.add_function(wrap_pyfunction!(build_order_book_levels, m)?)?;
    m.add_function(wrap_pyfunction!(parse_live_price_block, m)?)?;
    m.add_function(wrap_pyfunction!(parse_eod_price_block, m)?)?;
    m.add_function(wrap_pyfunction!(make_stock_row, m)?)?;
    m.add_function(wrap_pyfunction!(compute_market_breadth, m)?)?;
    Ok(())
}
