//! The Rust port of `app/domains/iboard/domain/`.
//!
//! Replace each `unimplemented!` with the port of the source function. Return `Err` where
//! the source throws or raises: the caller gets an error there too. After changing a
//! signature, run `rust-anything refresh` to regenerate the bindings. `rust-anything diff` checks
//! behavior against what the source recorded.

#![forbid(unsafe_code)]

use serde_json::json;

fn py_round(val: f64, ndigits: i32) -> f64 {
    if !val.is_finite() {
        return val;
    }
    let factor = 10_f64.powi(ndigits);
    let scaled = val * factor;
    if !scaled.is_finite() {
        return val;
    }
    scaled.round_ties_even() / factor
}

fn value_to_f64(v: &serde_json::Value) -> f64 {
    match v {
        serde_json::Value::Null => 0.0,
        serde_json::Value::Bool(b) => {
            if *b {
                1.0
            } else {
                0.0
            }
        }
        serde_json::Value::Number(n) => n.as_f64().unwrap_or(0.0),
        serde_json::Value::String(s) => s.trim().parse::<f64>().unwrap_or(0.0),
        serde_json::Value::Object(map) => {
            if let Some(serde_json::Value::String(tag)) = map.get("$num") {
                match tag.as_str() {
                    "-0" => -0.0,
                    "Infinity" => f64::INFINITY, // recorded-literal: pyconv $num tag
                    "-Infinity" => f64::NEG_INFINITY, // recorded-literal: pyconv $num tag
                    "NaN" => f64::NAN,
                    _ => 0.0,
                }
            } else {
                0.0
            }
        }
        _ => 0.0,
    }
}

fn value_to_i64(v: Option<&serde_json::Value>) -> Result<i64, String> {
    match v {
        None | Some(serde_json::Value::Null) => Ok(0),
        Some(serde_json::Value::Bool(b)) => Ok(if *b { 1 } else { 0 }),
        Some(serde_json::Value::Number(n)) => {
            if let Some(i) = n.as_i64() {
                Ok(i)
            } else if let Some(f) = n.as_f64() {
                if f == 0.0 {
                    Ok(0)
                } else {
                    Ok(f.trunc() as i64)
                }
            } else {
                Err("ValueError: invalid integer".to_string())
            }
        }
        Some(serde_json::Value::String(s)) => {
            if s.is_empty() {
                Ok(0)
            } else {
                s.trim().parse::<i64>().map_err(|_| {
                    format!("ValueError: invalid literal for int() with base 10: '{s}'")
                })
            }
        }
        Some(_) => Err(
            "TypeError: int() argument must be a string, a bytes-like object or a real number"
                .to_string(),
        ),
    }
}

fn get_field<'a>(
    obj: &'a serde_json::Value,
    key: &str,
) -> Result<Option<&'a serde_json::Value>, String> {
    match obj {
        serde_json::Value::Object(map) => Ok(map.get(key)),
        _ => Err("AttributeError: object has no attribute 'get'".to_string()),
    }
}

fn get_attr_or_key<'a>(obj: &'a serde_json::Value, key: &str) -> Option<&'a serde_json::Value> {
    if let Some(attrs) = obj.get("attrs").and_then(|a| a.as_object()) {
        return attrs.get(key);
    }
    obj.get(key)
}

/// Port of `safe_num` (`app/domains/iboard/domain/policy.py:22`).
pub fn safe_num(v: serde_json::Value) -> Result<f64, String> {
    Ok(value_to_f64(&v))
}

/// Port of `classify_price_status` (`app/domains/iboard/domain/policy.py:30`).
pub fn classify_price_status(
    last: f64,
    ceil_p: f64,
    flr_p: f64,
    chg: f64,
) -> Result<String, String> {
    if last >= ceil_p && ceil_p > 0.0 {
        return Ok("ceiling".to_string());
    }
    if last <= flr_p && flr_p > 0.0 {
        return Ok("floor".to_string());
    }
    if chg > 0.0 {
        return Ok("up".to_string());
    }
    if chg < 0.0 {
        return Ok("down".to_string());
    }
    Ok("ref".to_string())
}

/// Port of `build_order_book_levels` (`app/domains/iboard/domain/policy.py:43`).
///
/// `scale` defaults to `1.0` in the source.
pub fn build_order_book_levels(
    quote_row: serde_json::Value,
    side: String,
    scale: Option<f64>,
) -> Result<Vec<serde_json::Value>, String> {
    let scale = scale.unwrap_or(1.0);
    let decimals = if scale == 0.001 { 2 } else { 1 };
    let mut levels = Vec::new();
    for i in 1..=3 {
        let p_key = format!("{side}_price_{i}");
        let raw_p = match get_field(&quote_row, &p_key)? {
            Some(v) => value_to_f64(v),
            None => 0.0,
        };
        if raw_p > 0.0 {
            let price = py_round(raw_p * scale, decimals);
            let v_key = format!("{side}_vol_{i}");
            let vol = value_to_i64(get_field(&quote_row, &v_key)?)?;
            levels.push(json!({
                "$object": "OrderBookLevel",
                "attrs": {
                    "price": price,
                    "volume": vol,
                }
            }));
        }
    }
    Ok(levels)
}

/// Port of `parse_live_price_block` (`app/domains/iboard/domain/policy.py:57`).
///
/// `is_derivatives` defaults to `False` in the source.
pub fn parse_live_price_block(
    quote_row: serde_json::Value,
    is_derivatives: Option<bool>,
) -> Result<serde_json::Value, String> {
    let is_derivatives = is_derivatives.unwrap_or(false);
    let raw_close = get_field(&quote_row, "close_price")?.map_or(0.0, value_to_f64);
    let raw_ref = get_field(&quote_row, "reference_price")?.map_or(0.0, value_to_f64);
    let scale = if !is_derivatives && (raw_close >= 1000.0 || raw_ref >= 1000.0) {
        0.001
    } else {
        1.0
    };

    let bid_book = build_order_book_levels(quote_row.clone(), "bid".to_string(), Some(scale))?;
    let ask_book = build_order_book_levels(quote_row.clone(), "ask".to_string(), Some(scale))?;

    let mut total_bid: i64 = 0;
    let mut total_ask: i64 = 0;
    for i in 1..=3 {
        total_bid += value_to_i64(get_field(&quote_row, &format!("bid_vol_{i}"))?)?;
        total_ask += value_to_i64(get_field(&quote_row, &format!("ask_vol_{i}"))?)?;
    }
    let total_ba = total_bid + total_ask;
    let buy_r = if total_ba != 0 {
        ((total_bid as f64 / total_ba as f64) * 100.0).trunc() as i64
    } else {
        0
    };

    let decimals = if scale == 0.001 { 2 } else { 1 };
    let last_p = py_round(raw_close * scale, decimals);
    let ref_p = py_round(raw_ref * scale, decimals);
    let ceil_p = py_round(
        get_field(&quote_row, "ceiling_price")?.map_or(0.0, value_to_f64) * scale,
        decimals,
    );
    let flr_p = py_round(
        get_field(&quote_row, "floor_price")?.map_or(0.0, value_to_f64) * scale,
        decimals,
    );
    let high_p = py_round(
        get_field(&quote_row, "high_price")?.map_or(0.0, value_to_f64) * scale,
        decimals,
    );
    let low_p = py_round(
        get_field(&quote_row, "low_price")?.map_or(0.0, value_to_f64) * scale,
        decimals,
    );
    let chg = py_round(
        get_field(&quote_row, "price_change")?.map_or(0.0, value_to_f64) * scale,
        decimals,
    );
    let pct = py_round(
        get_field(&quote_row, "percent_change")?.map_or(0.0, value_to_f64),
        2,
    );

    let vol = value_to_i64(get_field(&quote_row, "volume_accumulated")?)?;
    let val_bil = py_round(
        get_field(&quote_row, "total_value")?.map_or(0.0, value_to_f64) / 1e9,
        2,
    );
    let foreign_buy = value_to_i64(get_field(&quote_row, "foreign_buy_volume")?)?;
    let foreign_sell = value_to_i64(get_field(&quote_row, "foreign_sell_volume")?)?;
    let foreign_room = value_to_i64(get_field(&quote_row, "foreign_room")?)?;

    Ok(json!({
        "last_p": last_p,
        "ref_p": ref_p,
        "ceil_p": ceil_p,
        "flr_p": flr_p,
        "high_p": high_p,
        "low_p": low_p,
        "chg": chg,
        "pct": pct,
        "vol": vol,
        "val_bil": val_bil,
        "buy_r": buy_r,
        "sell_r": 100 - buy_r,
        "foreign_buy": foreign_buy,
        "foreign_sell": foreign_sell,
        "foreign_room": foreign_room,
        "bid_book": bid_book,
        "ask_book": ask_book,
    }))
}

/// Port of `parse_eod_price_block` (`app/domains/iboard/domain/policy.py:111`).
///
/// `exchange` defaults to `"HOSE"` in the source.
pub fn parse_eod_price_block(
    rows: serde_json::Value,
    exchange: Option<String>,
) -> Result<serde_json::Value, String> {
    let exchange = exchange.unwrap_or_else(|| "HOSE".to_string());
    let is_falsy = match &rows {
        serde_json::Value::Null => true,
        serde_json::Value::Bool(b) => !*b,
        serde_json::Value::Number(n) => n.as_f64().unwrap_or(0.0) == 0.0,
        serde_json::Value::String(s) => s.is_empty(),
        serde_json::Value::Array(a) => a.is_empty(),
        serde_json::Value::Object(m) => m.is_empty(),
    };
    if is_falsy {
        return Ok(empty_eod_block());
    }
    let rows_arr = match &rows {
        serde_json::Value::Array(arr) => arr,
        _ => {
            return Err("TypeError: 'int' object is not subscriptable".to_string());
        }
    };

    let latest = &rows_arr[0];
    let prev = if rows_arr.len() > 1 {
        &rows_arr[1]
    } else {
        latest
    };

    let last_p = get_attr_or_key(latest, "close")
        .and_then(|v| v.as_f64())
        .ok_or_else(|| "AttributeError: missing close".to_string())?;
    let ref_p = if rows_arr.len() > 1 {
        get_attr_or_key(prev, "close")
            .and_then(|v| v.as_f64())
            .ok_or_else(|| "AttributeError: missing close".to_string())?
    } else {
        get_attr_or_key(latest, "open")
            .and_then(|v| v.as_f64())
            .ok_or_else(|| "AttributeError: missing open".to_string())?
    };

    let chg = py_round(last_p - ref_p, 2);
    let pct = if ref_p != 0.0 {
        py_round((chg / ref_p) * 100.0, 2)
    } else {
        0.0
    };

    let ratio = if exchange == "HOSE" {
        0.07
    } else if exchange == "HNX" {
        0.10
    } else {
        0.15
    };
    let ceil_p = py_round(ref_p * (1.0 + ratio), 2);
    let flr_p = py_round(ref_p * (1.0 - ratio), 2);

    let vol = value_to_i64(get_attr_or_key(latest, "volume"))?;
    let latest_val = get_attr_or_key(latest, "value")
        .and_then(|v| v.as_f64())
        .unwrap_or(0.0);
    let val_bil = py_round(
        if latest_val != 0.0 {
            latest_val / 1e9
        } else {
            (last_p * (vol as f64) * 1000.0) / 1e9
        },
        2,
    );

    let buy_vol = get_attr_or_key(latest, "buy_volume")
        .and_then(|v| v.as_i64())
        .unwrap_or(0);
    let sell_vol = get_attr_or_key(latest, "sell_volume")
        .and_then(|v| v.as_i64())
        .unwrap_or(0);
    let (buy_r, sell_r) = if buy_vol != 0 && sell_vol != 0 {
        let tot = buy_vol + sell_vol;
        let br = ((buy_vol as f64 / tot as f64) * 100.0).trunc() as i64;
        (br, 100 - br)
    } else {
        (0, 0)
    };

    let high_p = get_attr_or_key(latest, "high")
        .and_then(|v| v.as_f64())
        .unwrap_or(0.0);
    let low_p = get_attr_or_key(latest, "low")
        .and_then(|v| v.as_f64())
        .unwrap_or(0.0);
    let foreign_buy = value_to_i64(get_attr_or_key(latest, "foreign_buy_volume"))?;
    let foreign_sell = value_to_i64(get_attr_or_key(latest, "foreign_sell_volume"))?;

    Ok(json!({
        "last_p": last_p,
        "ref_p": ref_p,
        "chg": chg,
        "pct": pct,
        "ceil_p": ceil_p,
        "flr_p": flr_p,
        "high_p": high_p,
        "low_p": low_p,
        "vol": vol,
        "val_bil": val_bil,
        "buy_r": buy_r,
        "sell_r": sell_r,
        "foreign_buy": foreign_buy,
        "foreign_sell": foreign_sell,
        "foreign_room": 0,
        "bid_book": [],
        "ask_book": [],
    }))
}

fn empty_eod_block() -> serde_json::Value {
    json!({
        "last_p": 0.0,
        "ref_p": 0.0,
        "chg": 0.0,
        "pct": 0.0,
        "ceil_p": 0.0,
        "flr_p": 0.0,
        "high_p": 0.0,
        "low_p": 0.0,
        "vol": 0,
        "val_bil": 0.0,
        "buy_r": 0,
        "sell_r": 0,
        "foreign_buy": 0,
        "foreign_sell": 0,
        "foreign_room": 0,
        "bid_book": [],
        "ask_book": [],
    })
}

/// Port of `make_stock_row` (`app/domains/iboard/domain/policy.py:182`).
///
/// `category` defaults to `"listed"` in the source.
///
/// `sector` defaults to `None` in the source.
///
/// `expiry_date` defaults to `None` in the source.
pub fn make_stock_row(
    symbol: String,
    name: String,
    exchange: String,
    blk: serde_json::Value,
    sparkline: Vec<f64>,
    category: Option<String>,
    sector: Option<String>,
    expiry_date: Option<String>,
) -> Result<serde_json::Value, String> {
    let category = category.unwrap_or_else(|| "listed".to_string());
    let blk_obj = match &blk {
        serde_json::Value::Object(m) => m,
        serde_json::Value::Array(_) => {
            return Err("TypeError: list indices must be integers or slices, not str".to_string());
        }
        serde_json::Value::String(_) => {
            return Err("TypeError: string indices must be integers, not 'str'".to_string());
        }
        serde_json::Value::Bool(_) => {
            return Err("TypeError: 'bool' object is not subscriptable".to_string());
        }
        serde_json::Value::Null => {
            return Err("TypeError: 'NoneType' object is not subscriptable".to_string());
        }
        serde_json::Value::Number(n) => {
            if n.is_i64() || n.is_u64() {
                return Err("TypeError: 'int' object is not subscriptable".to_string());
            }
            return Err("TypeError: 'float' object is not subscriptable".to_string());
        }
    };
    let req_f64 = |key: &str| -> Result<f64, String> {
        blk_obj
            .get(key)
            .and_then(|v| v.as_f64())
            .ok_or_else(|| format!("KeyError: '{key}'"))
    };
    let req_val = |key: &str| -> Result<serde_json::Value, String> {
        blk_obj
            .get(key)
            .cloned()
            .ok_or_else(|| format!("KeyError: '{key}'"))
    };

    let last_p = req_f64("last_p")?;
    let ref_p = req_f64("ref_p")?;
    let ceil_p = req_f64("ceil_p")?;
    let flr_p = req_f64("flr_p")?;
    let high_p = req_f64("high_p")?;
    let low_p = req_f64("low_p")?;
    let chg = req_f64("chg")?;
    let pct = req_val("pct")?;
    let vol = req_val("vol")?;
    let val_bil = req_val("val_bil")?;

    let avg_decimals = if category != "derivatives" { 2 } else { 1 };
    let avg_price = py_round((high_p + low_p) / 2.0, avg_decimals);
    let status = classify_price_status(last_p, ceil_p, flr_p, chg)?;

    let buy_ratio = blk.get("buy_r").cloned().unwrap_or_else(|| json!(0));
    let sell_ratio = blk.get("sell_r").cloned().unwrap_or_else(|| json!(0));
    let foreign_buy = blk.get("foreign_buy").cloned().unwrap_or_else(|| json!(0));
    let foreign_sell = blk.get("foreign_sell").cloned().unwrap_or_else(|| json!(0));
    let foreign_room = blk.get("foreign_room").cloned().unwrap_or_else(|| json!(0));
    let bid_book = blk.get("bid_book").cloned().unwrap_or_else(|| json!([]));
    let ask_book = blk.get("ask_book").cloned().unwrap_or_else(|| json!([]));

    Ok(json!({
        "$object": "IBoardStockRow",
        "attrs": {
            "symbol": symbol,
            "name": name,
            "exchange": exchange,
            "last_price": last_p,
            "ref_price": ref_p,
            "ceiling_price": ceil_p,
            "floor_price": flr_p,
            "high_price": high_p,
            "low_price": low_p,
            "avg_price": avg_price,
            "change": chg,
            "change_percent": pct,
            "volume": vol,
            "value_billion": val_bil,
            "buy_ratio": buy_ratio,
            "sell_ratio": sell_ratio,
            "foreign_buy": foreign_buy,
            "foreign_sell": foreign_sell,
            "foreign_room": foreign_room,
            "status": status,
            "sparkline": sparkline,
            "bid_book": bid_book,
            "ask_book": ask_book,
            "category": category,
            "sector": sector,
            "expiry_date": expiry_date,
        }
    }))
}

/// Port of `compute_market_breadth` (`app/domains/iboard/domain/policy.py:230`).
///
/// `is_hnx` defaults to `False` in the source.
pub fn compute_market_breadth(
    today_bars: serde_json::Value,
    prev_bars: serde_json::Value,
    subset: serde_json::Value,
    is_hnx: Option<bool>,
) -> Result<serde_json::Value, String> {
    let is_hnx = is_hnx.unwrap_or(false);
    let mut adv: i64 = 0;
    let mut ceil: i64 = 0;
    let mut unch: i64 = 0;
    let mut dec: i64 = 0;
    let mut flr: i64 = 0;

    let ceil_mult = if is_hnx { 1.10 } else { 1.07 };
    let flr_mult = if is_hnx { 0.90 } else { 0.93 };

    let keys: Vec<serde_json::Value> = match &subset {
        serde_json::Value::Array(arr) => arr.clone(),
        serde_json::Value::String(s) => s
            .chars()
            .map(|c| serde_json::Value::String(c.to_string()))
            .collect(),
        serde_json::Value::Object(map) => {
            if let Some(serde_json::Value::Array(set_items)) = map.get("$set") {
                set_items.clone()
            } else {
                map.keys()
                    .map(|k| serde_json::Value::String(k.clone()))
                    .collect()
            }
        }
        serde_json::Value::Bool(_) => {
            return Err("TypeError: 'bool' object is not iterable".to_string());
        }
        serde_json::Value::Null => {
            return Err("TypeError: 'NoneType' object is not iterable".to_string());
        }
        serde_json::Value::Number(n) => {
            if n.is_i64() || n.is_u64() {
                return Err("TypeError: 'int' object is not iterable".to_string());
            }
            return Err("TypeError: 'float' object is not iterable".to_string());
        }
    };

    let check_in_container = |container: &serde_json::Value,
                              key: &serde_json::Value|
     -> Result<Option<String>, String> {
        match container {
            serde_json::Value::Object(map) => {
                if let Some(ks) = key.as_str()
                    && map.contains_key(ks)
                {
                    return Ok(Some(ks.to_string()));
                }
                Ok(None)
            }
            serde_json::Value::String(_) => {
                if key.is_string() {
                    Ok(None)
                } else {
                    let ktype = match key {
                        serde_json::Value::Number(n) if n.is_i64() || n.is_u64() => "int",
                        serde_json::Value::Number(_) => "float",
                        serde_json::Value::Bool(_) => "bool",
                        serde_json::Value::Null => "NoneType",
                        serde_json::Value::Array(_) => "list",
                        serde_json::Value::Object(_) => "dict",
                        serde_json::Value::String(_) => "str",
                    };
                    Err(format!(
                        "TypeError: 'in <string>' requires string as left operand, not {ktype}"
                    ))
                }
            }
            serde_json::Value::Array(_) => Ok(None),
            serde_json::Value::Bool(_) => {
                Err("TypeError: argument of type 'bool' is not iterable".to_string())
            }
            serde_json::Value::Null => {
                Err("TypeError: argument of type 'NoneType' is not iterable".to_string())
            }
            serde_json::Value::Number(n) => {
                if n.is_i64() || n.is_u64() {
                    Err("TypeError: argument of type 'int' is not iterable".to_string())
                } else {
                    Err("TypeError: argument of type 'float' is not iterable".to_string())
                }
            }
        }
    };

    for s_val in keys {
        let Some(s) = check_in_container(&today_bars, &s_val)? else {
            continue;
        };
        if check_in_container(&prev_bars, &s_val)?.is_none() {
            continue;
        }
        if let (Some(t_bar), Some(p_bar)) = (today_bars.get(&s), prev_bars.get(&s)) {
            let cur_p = get_attr_or_key(t_bar, "close")
                .and_then(|v| v.as_f64())
                .ok_or_else(|| "AttributeError: missing close".to_string())?;
            let pre_p = get_attr_or_key(p_bar, "close")
                .and_then(|v| v.as_f64())
                .ok_or_else(|| "AttributeError: missing close".to_string())?;
            if pre_p <= 0.0 {
                continue;
            }
            let chg_s = cur_p - pre_p;
            let c_ceil = py_round(pre_p * ceil_mult, 2);
            let c_flr = py_round(pre_p * flr_mult, 2);
            if cur_p >= c_ceil {
                ceil += 1;
                adv += 1;
            } else if cur_p <= c_flr {
                flr += 1;
                dec += 1;
            } else if chg_s > 0.0 {
                adv += 1;
            } else if chg_s < 0.0 {
                dec += 1;
            } else {
                unch += 1;
            }
        }
    }

    Ok(json!({
        "$object": "DNSEIndexBreadth", // recorded-literal: IBoardIndexBreadth alias in Python
        "attrs": {
            "advance": adv,
            "ceiling": ceil,
            "unchanged": unch,
            "decline": dec,
            "floor": flr,
        }
    }))
}
