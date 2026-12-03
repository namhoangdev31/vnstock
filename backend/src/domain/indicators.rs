use serde_json::json;

pub fn py_round(val: f64, ndigits: i32) -> f64 {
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

pub fn mean(vals: &[f64]) -> f64 {
    if vals.is_empty() {
        0.0
    } else {
        vals.iter().sum::<f64>() / (vals.len() as f64)
    }
}

pub fn stdev_sample(vals: &[f64]) -> f64 {
    if vals.len() < 2 {
        return 0.0;
    }
    let m = mean(vals);
    let var = vals.iter().map(|&x| (x - m) * (x - m)).sum::<f64>() / ((vals.len() - 1) as f64);
    var.sqrt()
}

pub fn pstdev(vals: &[f64]) -> f64 {
    if vals.is_empty() {
        return 0.0;
    }
    let m = mean(vals);
    let var = vals.iter().map(|&x| (x - m) * (x - m)).sum::<f64>() / (vals.len() as f64);
    var.sqrt()
}

pub fn compute_rsi(closes: &[f64], period: usize) -> Option<f64> {
    if closes.len() < period + 1 || period == 0 {
        return None;
    }
    let mut gains = Vec::with_capacity(closes.len() - 1);
    let mut losses = Vec::with_capacity(closes.len() - 1);
    for w in closes.windows(2) {
        let d = w[1] - w[0];
        gains.push(d.max(0.0));
        losses.push((-d).max(0.0));
    }
    let mut avg_gain = gains[..period].iter().sum::<f64>() / (period as f64);
    let mut avg_loss = losses[..period].iter().sum::<f64>() / (period as f64);
    for i in period..gains.len() {
        avg_gain = (avg_gain * ((period - 1) as f64) + gains[i]) / (period as f64);
        avg_loss = (avg_loss * ((period - 1) as f64) + losses[i]) / (period as f64);
    }
    if avg_loss == 0.0 {
        return Some(if avg_gain > 0.0 { 100.0 } else { 50.0 });
    }
    if avg_gain == 0.0 {
        return Some(0.0);
    }
    let rs = avg_gain / avg_loss;
    Some(py_round(100.0 - (100.0 / (1.0 + rs)), 2))
}

fn ema_series(values: &[f64], period: usize) -> Vec<f64> {
    if values.is_empty() {
        return Vec::new();
    }
    let k = 2.0 / ((period as f64) + 1.0);
    let mut ema = Vec::with_capacity(values.len());
    ema.push(values[0]);
    for &v in &values[1..] {
        let prev = *ema.last().unwrap_or(&0.0);
        ema.push(v * k + prev * (1.0 - k));
    }
    ema
}

pub fn compute_macd(closes: &[f64], fast: usize, slow: usize, signal: usize) -> serde_json::Value {
    if closes.len() < slow {
        return json!({ "dif": 0.0, "dea": 0.0, "hist": 0.0 });
    }
    let ema_fast = ema_series(closes, fast);
    let ema_slow = ema_series(closes, slow);
    let dif_series: Vec<f64> = ema_fast.iter().zip(ema_slow.iter()).map(|(&f, &s)| f - s).collect();
    let dea_series = ema_series(&dif_series, signal);
    let dif = *dif_series.last().unwrap_or(&0.0);
    let dea = *dea_series.last().unwrap_or(&0.0);
    let hist = (dif - dea) * 2.0;
    json!({
        "dif": py_round(dif, 4),
        "dea": py_round(dea, 4),
        "hist": py_round(hist, 4),
    })
}

pub fn compute_bollinger_bands(closes: &[f64], period: usize, num_std: f64) -> serde_json::Value {
    if closes.len() < period {
        let latest = *closes.last().unwrap_or(&0.0);
        return json!({
            "upper": py_round(latest, 2),
            "middle": py_round(latest, 2),
            "lower": py_round(latest, 2),
            "bandwidth": 0.0,
            "percent_b": 0.5,
        });
    }
    let window = &closes[closes.len() - period..];
    let middle = mean(window);
    let std = pstdev(window);
    let upper = middle + num_std * std;
    let lower = middle - num_std * std;
    let bandwidth = if middle > 1e-9 { (upper - lower) / middle } else { 0.0 };
    let latest = *closes.last().unwrap_or(&0.0);
    let band_range = upper - lower;
    let percent_b = if band_range > 1e-9 { (latest - lower) / band_range } else { 0.5 };
    json!({
        "upper": py_round(upper, 2),
        "middle": py_round(middle, 2),
        "lower": py_round(lower, 2),
        "bandwidth": py_round(bandwidth, 4),
        "percent_b": py_round(percent_b, 4),
    })
}

pub fn compute_atr(highs: &[f64], lows: &[f64], closes: &[f64], period: usize) -> Option<f64> {
    let n = closes.len();
    if n < period + 1 || highs.len() < n || lows.len() < n || period == 0 {
        return None;
    }
    let mut trs = Vec::with_capacity(n - 1);
    for i in 1..n {
        let tr = (highs[i] - lows[i])
            .max((highs[i] - closes[i - 1]).abs())
            .max((lows[i] - closes[i - 1]).abs());
        trs.push(tr);
    }
    let mut atr = trs[..period].iter().sum::<f64>() / (period as f64);
    for &tr in &trs[period..] {
        atr = (atr * ((period - 1) as f64) + tr) / (period as f64);
    }
    Some(py_round(atr, 2))
}

pub fn compute_vwap(prices: &[f64], volumes: &[f64]) -> Option<f64> {
    if prices.is_empty() || prices.len() != volumes.len() {
        return None;
    }
    let total_vol: f64 = volumes.iter().sum();
    if total_vol <= 0.0 {
        return Some(py_round(*prices.last().unwrap_or(&0.0), 2));
    }
    let cum: f64 = prices.iter().zip(volumes.iter()).map(|(&p, &v)| p * v).sum();
    Some(py_round(cum / total_vol, 2))
}

pub fn compute_parkinson_volatility(highs: &[f64], lows: &[f64], trading_days: usize) -> f64 {
    if highs.is_empty() || highs.len() != lows.len() {
        return 0.0;
    }
    let mut sum_sq = 0.0;
    let mut count = 0_usize;
    for (&h, &l) in highs.iter().zip(lows.iter()) {
        if h > 0.0 && l > 0.0 && h >= l {
            let ratio = h / l;
            if ratio > 1.0 {
                let lr = ratio.ln();
                sum_sq += lr * lr;
            }
            count += 1;
        }
    }
    if count == 0 {
        return 0.0;
    }
    let factor = (trading_days as f64) / (4.0 * std::f64::consts::LN_2 * (count as f64));
    py_round((factor * sum_sq).sqrt(), 4)
}

pub fn compute_historical_volatility(closes: &[f64], trading_days: usize) -> f64 {
    if closes.len() < 2 {
        return 0.0;
    }
    let log_rets: Vec<f64> = closes
        .windows(2)
        .filter(|w| w[0] > 0.0 && w[1] > 0.0)
        .map(|w| (w[1] / w[0]).ln())
        .collect();
    if log_rets.len() < 2 {
        return 0.0;
    }
    py_round(stdev_sample(&log_rets) * (trading_days as f64).sqrt(), 4)
}

pub fn compute_camarilla_pivots(high: f64, low: f64, close: f64) -> serde_json::Value {
    let diff = high - low;
    json!({
        "r4": py_round(close + diff * 1.1 / 2.0, 2),
        "r3": py_round(close + diff * 1.1 / 4.0, 2),
        "r2": py_round(close + diff * 1.1 / 6.0, 2),
        "r1": py_round(close + diff * 1.1 / 12.0, 2),
        "s1": py_round(close - diff * 1.1 / 12.0, 2),
        "s2": py_round(close - diff * 1.1 / 6.0, 2),
        "s3": py_round(close - diff * 1.1 / 4.0, 2),
        "s4": py_round(close - diff * 1.1 / 2.0, 2),
    })
}

pub fn predict_atc(
    current_price: f64,
    basis_zscore: f64,
    order_imbalance: f64,
    fii_net_flow: f64,
    vwap_diff: f64,
    volatility: f64,
) -> serde_json::Value {
    if current_price <= 0.0 {
        return json!({
            "expected_delta": 0.0,
            "projected_price": 0.0,
            "direction_bias": "NEUTRAL",
            "transition_score": 0.0,
            "confidence": 0.0,
            "model_type": "INVALID_INPUT",
        });
    }
    let max_delta = current_price * 0.07;
    let imbalance = order_imbalance.clamp(-1.0, 1.0);
    let non_linear_imbalance = imbalance.abs().powf(1.3).copysign(imbalance);
    let liquidity_stress = (basis_zscore.abs() - 1.0).clamp(0.0, 2.0);
    let interaction = -basis_zscore * 0.4 * (1.0 + imbalance.abs());
    let cascade = -liquidity_stress * (-imbalance).max(0.0) * 1.5;
    let flow_impact = (fii_net_flow.abs().ln_1p() * 0.05).copysign(fii_net_flow);
    let raw_delta =
        interaction + non_linear_imbalance * 2.2 + cascade + vwap_diff * 100.0 * 0.25 + flow_impact;
    let vol_scalar = (volatility / 0.15).clamp(0.5, 2.0);
    let expected_delta = (raw_delta * vol_scalar).clamp(-max_delta, max_delta);
    let confidence = (1.0 - volatility * 1.5).clamp(0.5, 0.95);
    let projected_price = py_round(current_price + expected_delta, 2);
    let direction_bias = if expected_delta > 0.3 {
        "BULLISH"
    } else if expected_delta < -0.3 {
        "BEARISH"
    } else {
        "NEUTRAL"
    };
    json!({
        "expected_delta": py_round(expected_delta, 2),
        "projected_price": projected_price,
        "direction_bias": direction_bias,
        "transition_score": py_round((expected_delta / 3.0).clamp(-1.0, 1.0), 4),
        "confidence": py_round(confidence, 4),
        "model_type": "NONLINEAR_HEURISTIC",
    })
}

pub fn simulate_monte_carlo(current_price: f64, volatility: f64, n_sims: usize) -> serde_json::Value {
    if current_price <= 0.0 {
        return json!({
            "p05": 0.0,
            "p50": 0.0,
            "p95": 0.0,
            "mc_max_drawdown_p50": 0.0,
            "var_95": 0.0,
            "cvar_95": 0.0,
        });
    }
    let effective_vol = (if volatility > 0.0 { volatility } else { 0.20 }).clamp(0.05, 0.60);
    let steps = 8_usize;
    let dt = 1.0 / 252.0 / (steps as f64);
    let mu_step = (-0.5 * effective_vol * effective_vol) * dt;
    let vol_step = effective_vol * dt.sqrt();
    let floor_limit = current_price * 0.93;
    let ceiling_limit = current_price * 1.07;

    let mut state = 42_u64.wrapping_add(0x9E37_79B9_7F4A_7C15);
    let mut next_u = || -> f64 {
        state = state.wrapping_add(0x9E37_79B9_7F4A_7C15);
        let mut z = state;
        z = (z ^ (z >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
        z = (z ^ (z >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
        z ^= z >> 31;
        ((z >> 11) as f64 + 0.5) / ((1_u64 << 53) as f64)
    };

    let mut final_prices = Vec::with_capacity(n_sims);
    let mut max_dds = Vec::with_capacity(n_sims);
    for _ in 0..n_sims {
        let mut price = current_price;
        let mut running_max = current_price;
        let mut max_dd = 0.0_f64;
        for _ in 0..steps {
            let u1 = next_u().max(1e-12);
            let u2 = next_u();
            let z = (-2.0 * u1.ln()).sqrt() * (2.0 * std::f64::consts::PI * u2).cos();
            price = (price * (mu_step + vol_step * z).exp()).clamp(floor_limit, ceiling_limit);
            if price > running_max {
                running_max = price;
            }
            let dd = (running_max - price) / running_max;
            if dd > max_dd {
                max_dd = dd;
            }
        }
        final_prices.push(price);
        max_dds.push(max_dd);
    }

    let mut returns: Vec<f64> = final_prices
        .iter()
        .map(|&p| (p - current_price) / current_price)
        .collect();
    final_prices.sort_by(f64::total_cmp);
    max_dds.sort_by(f64::total_cmp);
    returns.sort_by(f64::total_cmp);

    let pct_lin = |sorted: &[f64], q: f64| -> f64 {
        if sorted.is_empty() {
            return 0.0;
        }
        let pos = (q / 100.0) * ((sorted.len() - 1) as f64);
        let lo = pos.floor() as usize;
        let hi = pos.ceil() as usize;
        let frac = pos - (lo as f64);
        sorted[lo] * (1.0 - frac) + sorted[hi] * frac
    };

    let p05 = pct_lin(&final_prices, 5.0);
    let p50 = pct_lin(&final_prices, 50.0);
    let p95 = pct_lin(&final_prices, 95.0);
    let dd_p50 = pct_lin(&max_dds, 50.0);
    let var_95 = pct_lin(&returns, 5.0);
    let tail: Vec<f64> = returns.iter().copied().filter(|&r| r <= var_95).collect();
    let cvar_95 = if tail.is_empty() { var_95 } else { mean(&tail) };

    json!({
        "p05": py_round(p05, 2),
        "p50": py_round(p50, 2),
        "p95": py_round(p95, 2),
        "mc_max_drawdown_p50": py_round(dd_p50 * 100.0, 4),
        "var_95": py_round(var_95 * 100.0, 4),
        "cvar_95": py_round(cvar_95 * 100.0, 4),
    })
}

pub fn simulate_monte_carlo_paths(current_price: f64, volatility: f64, n_sims: usize) -> Vec<f64> {
    if current_price <= 0.0 || n_sims == 0 {
        return Vec::new();
    }
    let effective_vol = (if volatility > 0.0 { volatility } else { 0.20 }).clamp(0.05, 0.60);
    let steps = 8_usize;
    let dt = 1.0 / 252.0 / (steps as f64);
    let mu_step = (-0.5 * effective_vol * effective_vol) * dt;
    let vol_step = effective_vol * dt.sqrt();
    let floor_limit = current_price * 0.93;
    let ceiling_limit = current_price * 1.07;

    let mut state = 42_u64.wrapping_add(0x9E37_79B9_7F4A_7C15);
    let mut next_u = || -> f64 {
        state = state.wrapping_add(0x9E37_79B9_7F4A_7C15);
        let mut z = state;
        z = (z ^ (z >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
        z = (z ^ (z >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
        z ^= z >> 31;
        ((z >> 11) as f64 + 0.5) / ((1_u64 << 53) as f64)
    };

    let mut final_prices = Vec::with_capacity(n_sims);
    for _ in 0..n_sims {
        let mut price = current_price;
        for _ in 0..steps {
            let u1 = next_u().max(1e-12);
            let u2 = next_u();
            let z = (-2.0 * u1.ln()).sqrt() * (2.0 * std::f64::consts::PI * u2).cos();
            price = (price * (mu_step + vol_step * z).exp()).clamp(floor_limit, ceiling_limit);
        }
        final_prices.push(price);
    }
    final_prices
}

pub fn vn_session_phase() -> &'static str {
    use chrono::Timelike;
    let now = chrono::Utc::now().with_timezone(&chrono_tz::Asia::Ho_Chi_Minh);
    let mins = now.hour() * 60 + now.minute();
    if mins < 8 * 60 + 45 {
        "PRE_OPEN"
    } else if mins < 9 * 60 {
        "ATO"
    } else if mins < 11 * 60 + 30 {
        "MORNING_CONTINUOUS"
    } else if mins < 13 * 60 {
        "MIDDAY_BREAK"
    } else if mins < 14 * 60 + 30 {
        "AFTERNOON_CONTINUOUS"
    } else if mins < 14 * 60 + 45 {
        "ATC"
    } else {
        "POST_MARKET"
    }
}
