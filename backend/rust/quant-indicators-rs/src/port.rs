//! The Rust port of `app/domains/quant/domain/indicators.py`.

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

fn mean(vals: &[f64]) -> f64 {
    if vals.is_empty() {
        return 0.0;
    }
    vals.iter().sum::<f64>() / (vals.len() as f64)
}

fn stdev_sample(vals: &[f64]) -> f64 {
    if vals.len() < 2 {
        return 0.0;
    }
    let m = mean(vals);
    let var: f64 = vals.iter().map(|&x| (x - m) * (x - m)).sum::<f64>() / ((vals.len() - 1) as f64);
    var.sqrt()
}

fn pstdev(vals: &[f64]) -> f64 {
    if vals.is_empty() {
        return 0.0;
    }
    let m = mean(vals);
    let var: f64 = vals.iter().map(|&x| (x - m) * (x - m)).sum::<f64>() / (vals.len() as f64);
    var.sqrt()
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

fn percentile_linear(sorted: &[f64], q: f64) -> f64 {
    if sorted.is_empty() {
        return 0.0;
    }
    if sorted.len() == 1 {
        return sorted[0];
    }
    let pos = (q / 100.0) * ((sorted.len() - 1) as f64);
    let lo = pos.floor() as usize;
    let hi = pos.ceil() as usize;
    let frac = pos - (lo as f64);
    sorted[lo] * (1.0 - frac) + sorted[hi] * frac
}

/// Port of `compute_rsi` (`app/domains/quant/domain/indicators.py:14`).
pub fn compute_rsi(closes: Vec<f64>, period: i64) -> Result<Option<f64>, String> {
    let p = period.max(1) as usize;
    if closes.len() < p + 1 {
        return Ok(None);
    }
    let mut gains = Vec::with_capacity(closes.len() - 1);
    let mut losses = Vec::with_capacity(closes.len() - 1);
    for w in closes.windows(2) {
        let d = w[1] - w[0];
        gains.push(d.max(0.0));
        losses.push((-d).max(0.0));
    }
    let mut avg_gain = gains[..p].iter().sum::<f64>() / (p as f64);
    let mut avg_loss = losses[..p].iter().sum::<f64>() / (p as f64);
    for i in p..gains.len() {
        avg_gain = (avg_gain * ((p - 1) as f64) + gains[i]) / (p as f64);
        avg_loss = (avg_loss * ((p - 1) as f64) + losses[i]) / (p as f64);
    }
    if avg_loss == 0.0 {
        return Ok(Some(if avg_gain > 0.0 { 100.0 } else { 50.0 }));
    }
    if avg_gain == 0.0 {
        return Ok(Some(0.0));
    }
    let rs = avg_gain / avg_loss;
    let rsi = 100.0 - (100.0 / (1.0 + rs));
    Ok(Some(py_round(rsi, 2)))
}

/// Port of `compute_macd` (`app/domains/quant/domain/indicators.py:55`).
pub fn compute_macd(
    closes: Vec<f64>,
    fast: i64,
    slow: i64,
    signal: i64,
) -> Result<serde_json::Value, String> {
    let slow_u = slow.max(1) as usize;
    if closes.len() < slow_u {
        return Ok(json!({ "dif": 0.0, "dea": 0.0, "hist": 0.0 }));
    }
    let ema_fast = ema_series(&closes, fast.max(1) as usize);
    let ema_slow = ema_series(&closes, slow_u);
    let dif_series: Vec<f64> = ema_fast
        .iter()
        .zip(ema_slow.iter())
        .map(|(&f, &s)| f - s)
        .collect();
    let dea_series = ema_series(&dif_series, signal.max(1) as usize);
    let dif = *dif_series.last().unwrap_or(&0.0);
    let dea = *dea_series.last().unwrap_or(&0.0);
    let hist = (dif - dea) * 2.0;
    Ok(json!({
        "dif": py_round(dif, 4),
        "dea": py_round(dea, 4),
        "hist": py_round(hist, 4),
    }))
}

/// Port of `compute_bollinger_bands` (`app/domains/quant/domain/indicators.py:82`).
pub fn compute_bollinger_bands(
    closes: Vec<f64>,
    period: i64,
    num_std: f64,
) -> Result<serde_json::Value, String> {
    let p = period.max(1) as usize;
    if closes.len() < p {
        let latest = *closes.last().unwrap_or(&0.0);
        return Ok(json!({
            "upper": py_round(latest, 2),
            "middle": py_round(latest, 2),
            "lower": py_round(latest, 2),
            "bandwidth": 0.0,
            "percent_b": 0.5,
        }));
    }
    let window = &closes[closes.len() - p..];
    let middle = mean(window);
    let std = pstdev(window);
    let upper = middle + num_std * std;
    let lower = middle - num_std * std;
    let bandwidth = if middle > 1e-9 {
        (upper - lower) / middle
    } else {
        0.0
    };
    let latest = *closes.last().unwrap_or(&0.0);
    let band_range = upper - lower;
    let percent_b = if band_range > 1e-9 {
        (latest - lower) / band_range
    } else {
        0.5
    };
    Ok(json!({
        "upper": py_round(upper, 2),
        "middle": py_round(middle, 2),
        "lower": py_round(lower, 2),
        "bandwidth": py_round(bandwidth, 4),
        "percent_b": py_round(percent_b, 4),
    }))
}

/// Port of `compute_atr` (`app/domains/quant/domain/indicators.py:119`).
pub fn compute_atr(
    highs: Vec<f64>,
    lows: Vec<f64>,
    closes: Vec<f64>,
    period: i64,
) -> Result<Option<f64>, String> {
    let p = period.max(1) as usize;
    let n = closes.len();
    if n < p + 1 || highs.len() < n || lows.len() < n {
        return Ok(None);
    }
    let mut true_ranges = Vec::with_capacity(n - 1);
    for i in 1..n {
        let tr = (highs[i] - lows[i])
            .max((highs[i] - closes[i - 1]).abs())
            .max((lows[i] - closes[i - 1]).abs());
        true_ranges.push(tr);
    }
    if true_ranges.len() < p {
        return Ok(None);
    }
    let mut atr = true_ranges[..p].iter().sum::<f64>() / (p as f64);
    for &tr in &true_ranges[p..] {
        atr = (atr * ((p - 1) as f64) + tr) / (p as f64);
    }
    Ok(Some(py_round(atr, 2)))
}

/// Port of `compute_vwap` (`app/domains/quant/domain/indicators.py:149`).
pub fn compute_vwap(prices: Vec<f64>, volumes: Vec<f64>) -> Result<Option<f64>, String> {
    if prices.is_empty() || volumes.is_empty() || prices.len() != volumes.len() {
        return Ok(None);
    }
    let total_vol: f64 = volumes.iter().sum();
    if total_vol <= 0.0 {
        return Ok(Some(py_round(*prices.last().unwrap_or(&0.0), 2)));
    }
    let cum_notional: f64 = prices
        .iter()
        .zip(volumes.iter())
        .map(|(&p, &v)| p * v)
        .sum();
    Ok(Some(py_round(cum_notional / total_vol, 2)))
}

/// Port of `compute_parkinson_volatility` (`app/domains/quant/domain/indicators.py:168`).
pub fn compute_parkinson_volatility(
    highs: Vec<f64>,
    lows: Vec<f64>,
    trading_days: i64,
) -> Result<f64, String> {
    let n = highs.len();
    if n == 0 || lows.len() != n {
        return Ok(0.0);
    }
    let mut sum_sq_log = 0.0;
    let mut valid_count = 0_usize;
    for (&h_val, &l_val) in highs.iter().zip(lows.iter()) {
        if h_val > 0.0 && l_val > 0.0 && h_val >= l_val {
            let ratio = h_val / l_val;
            if ratio > 1.0 {
                let lr = ratio.ln();
                sum_sq_log += lr * lr;
            }
            valid_count += 1;
        }
    }
    if valid_count == 0 {
        return Ok(0.0);
    }
    let factor = (trading_days as f64) / (4.0 * std::f64::consts::LN_2 * (valid_count as f64));
    let vol = (factor * sum_sq_log).sqrt();
    Ok(py_round(vol, 4))
}

/// Port of `compute_historical_volatility` (`app/domains/quant/domain/indicators.py:200`).
pub fn compute_historical_volatility(closes: Vec<f64>, trading_days: i64) -> Result<f64, String> {
    if closes.len() < 2 {
        return Ok(0.0);
    }
    let mut log_returns = Vec::new();
    for w in closes.windows(2) {
        if w[1] > 0.0 && w[0] > 0.0 {
            log_returns.push((w[1] / w[0]).ln());
        }
    }
    if log_returns.len() < 2 {
        return Ok(0.0);
    }
    let ann_vol = stdev_sample(&log_returns) * (trading_days as f64).sqrt();
    Ok(py_round(ann_vol, 4))
}

/// Port of `compute_camarilla_pivots` (`app/domains/quant/domain/indicators.py:222`).
pub fn compute_camarilla_pivots(
    high: f64,
    low: f64,
    close: f64,
) -> Result<serde_json::Value, String> {
    let diff = high - low;
    Ok(json!({
        "r4": py_round(close + diff * 1.1 / 2.0, 2),
        "r3": py_round(close + diff * 1.1 / 4.0, 2),
        "r2": py_round(close + diff * 1.1 / 6.0, 2),
        "r1": py_round(close + diff * 1.1 / 12.0, 2),
        "s1": py_round(close - diff * 1.1 / 12.0, 2),
        "s2": py_round(close - diff * 1.1 / 6.0, 2),
        "s3": py_round(close - diff * 1.1 / 4.0, 2),
        "s4": py_round(close - diff * 1.1 / 2.0, 2),
    }))
}

/// Port of `compute_zscore` (`app/domains/quant/domain/indicators.py:250`).
pub fn compute_zscore(value: f64, mean_val: f64, std: f64) -> Result<f64, String> {
    if std <= 1e-9 {
        return Ok(0.0);
    }
    Ok(py_round((value - mean_val) / std, 4))
}

/// Port of `compute_rsi_smooth` (`app/domains/quant/domain/indicators.py:257`).
pub fn compute_rsi_smooth(closes: Vec<f64>, period: i64) -> Result<Option<f64>, String> {
    let Some(rsi_val) = compute_rsi(closes, period)? else {
        return Ok(None);
    };
    let k = 5.0;
    let signal = 2.0 / (1.0 + (-k * (rsi_val - 50.0) / 50.0).exp()) - 1.0;
    Ok(Some(py_round(signal.clamp(-1.0, 1.0), 4)))
}

/// Port of `detect_market_regime` (`app/domains/quant/domain/indicators.py:277`).
pub fn detect_market_regime(
    closes: Vec<f64>,
    highs: serde_json::Value,
    lows: serde_json::Value,
    window: i64,
) -> Result<String, String> {
    let highs: Option<Vec<f64>> = highs
        .as_array()
        .map(|a| a.iter().filter_map(|v| v.as_f64()).collect());
    let lows: Option<Vec<f64>> = lows
        .as_array()
        .map(|a| a.iter().filter_map(|v| v.as_f64()).collect());
    let w = window.max(1) as usize;
    let n = closes.len();
    if n < w + 2 {
        return Ok("RANGING".to_string());
    }
    let short_window = (w / 2).max(5);
    let hv_short = compute_historical_volatility(closes[n - short_window..].to_vec(), 252)?;
    let hv_long = compute_historical_volatility(closes[n - w..].to_vec(), 252)?;
    if hv_long > 1e-9 && hv_short > 1.6 * hv_long {
        return Ok("VOLATILE".to_string());
    }

    if let (Some(h), Some(lo)) = (highs, lows)
        && !h.is_empty()
        && !lo.is_empty()
        && h.len() > w
        && lo.len() > w
    {
        let mut tr_list = Vec::with_capacity(n - 1);
        let mut dm_plus_list = Vec::with_capacity(n - 1);
        let mut dm_minus_list = Vec::with_capacity(n - 1);
        for i in 1..n {
            let tr = (h[i] - lo[i])
                .max((h[i] - closes[i - 1]).abs())
                .max((lo[i] - closes[i - 1]).abs());
            tr_list.push(tr);
            let up = h[i] - h[i - 1];
            let down = lo[i - 1] - lo[i];
            dm_plus_list.push(if up > down && up > 0.0 { up } else { 0.0 });
            dm_minus_list.push(if down > up && down > 0.0 { down } else { 0.0 });
        }
        if tr_list.len() >= w {
            let atr_raw = mean(&tr_list[tr_list.len() - w..]);
            let atr_w = if atr_raw == 0.0 { 1e-9 } else { atr_raw };
            let di_plus = 100.0 * mean(&dm_plus_list[dm_plus_list.len() - w..]) / atr_w;
            let di_minus = 100.0 * mean(&dm_minus_list[dm_minus_list.len() - w..]) / atr_w;
            let dx = 100.0 * (di_plus - di_minus).abs() / (di_plus + di_minus + 1e-9);
            return Ok(if dx > 25.0 { "TRENDING" } else { "RANGING" }.to_string());
        }
    }

    let window_closes = &closes[n - w..];
    let mid = w / 2;
    let first_half = mean(&window_closes[..mid]);
    let second_half = mean(&window_closes[mid..]);
    let max_c = window_closes
        .iter()
        .copied()
        .fold(f64::NEG_INFINITY, f64::max);
    let min_c = window_closes.iter().copied().fold(f64::INFINITY, f64::min);
    let trend_strength = (second_half - first_half).abs() / (max_c - min_c + 1e-9);
    Ok(if trend_strength > 0.25 {
        "TRENDING"
    } else {
        "RANGING"
    }
    .to_string())
}

/// Port of `compute_sma` (`app/domains/quant/domain/indicators.py:352`).
pub fn compute_sma(values: Vec<serde_json::Value>, period: i64) -> Result<Option<f64>, String> {
    let p = period.max(1) as usize;
    if values.len() < p {
        return Ok(None);
    }
    let mut sum = 0.0;
    for v in &values[values.len() - p..] {
        let f = v
            .as_f64()
            .ok_or_else(|| "TypeError: unsupported operand type(s) for +".to_string())?;
        sum += f;
    }
    Ok(Some(py_round(sum / (p as f64), 2)))
}

/// Port of `compute_roc` (`app/domains/quant/domain/indicators.py:364`).
pub fn compute_roc(closes: Vec<f64>, period: i64) -> Result<f64, String> {
    let p = period.max(1) as usize;
    if closes.len() < p + 1 {
        return Ok(0.0);
    }
    let prev = closes[closes.len() - (p + 1)];
    if prev.abs() < 1e-9 {
        return Ok(0.0);
    }
    let roc = (closes[closes.len() - 1] - prev) / prev;
    Ok(py_round(roc.clamp(-1.0, 1.0), 4))
}

/// Port of `compute_linear_regression_slope` (`app/domains/quant/domain/indicators.py:380`).
pub fn compute_linear_regression_slope(values: Vec<f64>, window: i64) -> Result<f64, String> {
    let n = (window.max(0) as usize).min(values.len());
    if n < 3 {
        return Ok(0.0);
    }
    let series = &values[values.len() - n..];
    let x_mean = ((n - 1) as f64) / 2.0;
    let y_mean = mean(series);
    if y_mean.abs() < 1e-9 {
        return Ok(0.0);
    }
    let numerator: f64 = series
        .iter()
        .enumerate()
        .map(|(i, &y)| ((i as f64) - x_mean) * (y - y_mean))
        .sum();
    let denominator: f64 = (0..n).map(|i| ((i as f64) - x_mean).powi(2)).sum();
    if denominator.abs() < 1e-9 {
        return Ok(0.0);
    }
    let slope = numerator / denominator;
    let normalized = slope / y_mean * (n as f64);
    Ok(py_round(normalized.clamp(-1.0, 1.0), 4))
}

/// Port of `compute_adaptive_zscore` (`app/domains/quant/domain/indicators.py:415`).
pub fn compute_adaptive_zscore(value: f64, series: Vec<f64>, window: i64) -> Result<f64, String> {
    if series.len() < 5 {
        return Ok(py_round((value / 5.0).clamp(-5.0, 5.0), 4));
    }
    let w = (window.max(1) as usize).min(series.len());
    let relevant = &series[series.len() - w..];
    if relevant.len() < 5 {
        return Ok(py_round((value / 5.0).clamp(-5.0, 5.0), 4));
    }
    let mean_val = mean(relevant);
    let std_val = pstdev(relevant);
    if std_val < 1e-9 {
        return Ok(0.0);
    }
    let z = (value - mean_val) / std_val;
    Ok(py_round(z.clamp(-5.0, 5.0), 4))
}

/// Port of `compute_entropy` (`app/domains/quant/domain/indicators.py:444`).
pub fn compute_entropy(distribution: Vec<f64>) -> Result<f64, String> {
    if distribution.is_empty() {
        return Ok(0.0);
    }
    let abs_vals: Vec<f64> = distribution.iter().map(|v| v.abs()).collect();
    let total: f64 = abs_vals.iter().sum();
    if total < 1e-9 {
        return Ok(0.0);
    }
    let n = abs_vals.len();
    let max_entropy = if n > 1 { (n as f64).ln() } else { 1.0 };
    let h: f64 = abs_vals
        .iter()
        .map(|&v| v / total)
        .filter(|&p| p > 1e-12)
        .map(|p| -p * (p + 1e-12).ln())
        .sum();
    if max_entropy > 1e-9 {
        Ok(py_round(h / max_entropy, 4))
    } else {
        Ok(0.0)
    }
}

/// Port of `compute_exponential_smoothing` (`app/domains/quant/domain/indicators.py:471`).
pub fn compute_exponential_smoothing(values: Vec<f64>, alpha: f64) -> Result<Vec<f64>, String> {
    if values.is_empty() {
        return Ok(Vec::new());
    }
    let mut smoothed = Vec::with_capacity(values.len());
    smoothed.push(values[0]);
    for &v in &values[1..] {
        let prev = *smoothed.last().unwrap_or(&0.0);
        smoothed.push(alpha * v + (1.0 - alpha) * prev);
    }
    Ok(smoothed)
}

// ---------- Special math helpers (Beta / Student-t / Erfc) ----------

fn ln_gamma(z: f64) -> f64 {
    const COEFFS: [f64; 9] = [
        0.999_999_999_999_809_9,
        676.520_368_121_885_1,
        -1_259.139_216_722_402_8,
        771.323_428_777_653_1,
        -176.615_029_162_140_6,
        12.507_343_278_686_905,
        -0.138_571_095_265_720_12,
        9.984_369_578_019_572e-6,
        1.505_632_735_149_311_6e-7,
    ];
    if z < 0.5 {
        std::f64::consts::PI.ln() - ((std::f64::consts::PI * z).sin()).ln() - ln_gamma(1.0 - z)
    } else {
        let z = z - 1.0;
        let mut x = COEFFS[0];
        for (i, &c) in COEFFS.iter().enumerate().skip(1) {
            x += c / (z + (i as f64));
        }
        let t = z + 7.5;
        0.5 * (2.0 * std::f64::consts::PI).ln() + (z + 0.5) * t.ln() - t + x.ln()
    }
}

fn betacf(a: f64, b: f64, x: f64) -> f64 {
    const MAXIT: usize = 200;
    const EPS: f64 = 3.0e-15;
    const FPMIN: f64 = 1.0e-300;
    let qab = a + b;
    let qap = a + 1.0;
    let qam = a - 1.0;
    let mut c = 1.0;
    let mut d = 1.0 - qab * x / qap;
    if d.abs() < FPMIN {
        d = FPMIN;
    }
    d = 1.0 / d;
    let mut h = d;
    for m in 1..=MAXIT {
        let mf = m as f64;
        let m2 = 2.0 * mf;
        let aa = mf * (b - mf) * x / ((qam + m2) * (a + m2));
        d = 1.0 + aa * d;
        if d.abs() < FPMIN {
            d = FPMIN;
        }
        c = 1.0 + aa / c;
        if c.abs() < FPMIN {
            c = FPMIN;
        }
        d = 1.0 / d;
        h *= d * c;
        let aa = -(a + mf) * (qab + mf) * x / ((a + m2) * (qap + m2));
        d = 1.0 + aa * d;
        if d.abs() < FPMIN {
            d = FPMIN;
        }
        c = 1.0 + aa / c;
        if c.abs() < FPMIN {
            c = FPMIN;
        }
        d = 1.0 / d;
        let del = d * c;
        h *= del;
        if (del - 1.0).abs() < EPS {
            break;
        }
    }
    h
}

fn betainc(a: f64, b: f64, x: f64) -> f64 {
    if x <= 0.0 {
        return 0.0;
    }
    if x >= 1.0 {
        return 1.0;
    }
    let bt = (ln_gamma(a + b) - ln_gamma(a) - ln_gamma(b) + a * x.ln() + b * (1.0 - x).ln()).exp();
    if x < (a + 1.0) / (a + b + 2.0) {
        bt * betacf(a, b, x) / a
    } else {
        1.0 - bt * betacf(b, a, 1.0 - x) / b
    }
}

fn student_t_sf(abs_t: f64, df: f64) -> f64 {
    if !abs_t.is_finite() {
        return 0.0;
    }
    let x = df / (df + abs_t * abs_t);
    0.5 * betainc(df / 2.0, 0.5, x)
}

fn student_t_cdf(t_val: f64, df: f64) -> f64 {
    if t_val >= 0.0 {
        1.0 - student_t_sf(t_val, df)
    } else {
        student_t_sf(-t_val, df)
    }
}

fn student_t_ppf(q: f64, df: f64) -> f64 {
    if q <= 0.0 {
        return f64::NEG_INFINITY;
    }
    if q >= 1.0 {
        return f64::INFINITY;
    }
    if (q - 0.5).abs() < 1e-15 {
        return 0.0;
    }
    let mut lo = -1000.0;
    let mut hi = 1000.0;
    while student_t_cdf(lo, df) > q {
        lo *= 2.0;
    }
    while student_t_cdf(hi, df) < q {
        hi *= 2.0;
    }
    for _ in 0..80 {
        let mid = 0.5 * (lo + hi);
        if student_t_cdf(mid, df) < q {
            lo = mid;
        } else {
            hi = mid;
        }
    }
    0.5 * (lo + hi)
}

/// Port of `compute_linear_regression_slope_v2` (`app/domains/quant/domain/indicators.py:497`).
pub fn compute_linear_regression_slope_v2(
    values: Vec<f64>,
    window: i64,
) -> Result<serde_json::Value, String> {
    let n = (window.max(0) as usize).min(values.len());
    let fallback = json!({
        "slope_normalized": 0.0,
        "r_squared": 0.0,
        "p_value": 1.0,
        "slope_significant": false,
    });
    if n < 3 {
        return Ok(fallback);
    }
    let series = &values[values.len() - n..];
    let y_mean = mean(series);
    if y_mean.abs() < 1e-9 {
        return Ok(fallback);
    }
    let x_mean = ((n - 1) as f64) / 2.0;
    let ss_xx: f64 = (0..n).map(|i| ((i as f64) - x_mean).powi(2)).sum();
    let ss_yy: f64 = series.iter().map(|&y| (y - y_mean).powi(2)).sum();
    let ss_xy: f64 = series
        .iter()
        .enumerate()
        .map(|(i, &y)| ((i as f64) - x_mean) * (y - y_mean))
        .sum();
    if ss_xx <= 0.0 || ss_yy <= 0.0 {
        return Ok(fallback);
    }
    let slope = ss_xy / ss_xx;
    let r = (ss_xy / (ss_xx * ss_yy).sqrt()).clamp(-1.0, 1.0);
    let r_sq_raw = r * r;
    let df = (n - 2) as f64;
    let p_raw = if (1.0 - r_sq_raw) <= 1e-30 {
        0.0
    } else {
        let t_stat = r * (df / (1.0 - r_sq_raw)).sqrt();
        2.0 * student_t_sf(t_stat.abs(), df)
    };
    let slope_norm = py_round((slope / y_mean * (n as f64)).clamp(-1.0, 1.0), 4);
    let r_squared = py_round(r_sq_raw, 4);
    let p_value = py_round(p_raw, 6);
    let significant = p_value < 0.05 && r_squared > 0.3;
    Ok(json!({
        "slope_normalized": slope_norm,
        "r_squared": r_squared,
        "p_value": p_value,
        "slope_significant": significant,
    }))
}

/// Port of `normalize_flow_robust` (`app/domains/quant/domain/indicators.py:565`).
pub fn normalize_flow_robust(
    current_val: f64,
    history_vals: Vec<f64>,
    fallback_scale: f64,
) -> Result<f64, String> {
    if history_vals.len() < 5 {
        return Ok(py_round((current_val / fallback_scale).clamp(-1.0, 1.0), 4));
    }
    let mut all = history_vals;
    all.push(current_val);
    if all.iter().any(|v| !v.is_finite()) {
        return Ok(py_round((current_val / fallback_scale).clamp(-1.0, 1.0), 4));
    }
    all.sort_by(f64::total_cmp);
    let med = percentile_linear(&all, 50.0);
    let q25 = percentile_linear(&all, 25.0);
    let q75 = percentile_linear(&all, 75.0);
    let iqr = q75 - q25;
    let scale = if iqr == 0.0 { 1.0 } else { iqr };
    let normalized = (current_val - med) / scale;
    let clipped = normalized.clamp(-3.0, 3.0);
    Ok(py_round(clipped / 3.0, 4))
}

/// Port of `compute_historical_volatility_v2` (`app/domains/quant/domain/indicators.py:600`).
pub fn compute_historical_volatility_v2(
    closes: Vec<f64>,
    trading_days: i64,
) -> Result<serde_json::Value, String> {
    if closes.len() < 2 {
        return Ok(json!({ "hv": 0.0, "kurtosis": 0.0, "skewness": 0.0 }));
    }
    let valid: Vec<f64> = closes.into_iter().filter(|&c| c > 0.0).collect();
    if valid.len() < 2 {
        return Ok(json!({ "hv": 0.0, "kurtosis": 0.0, "skewness": 0.0 }));
    }
    let log_returns: Vec<f64> = valid.windows(2).map(|w| (w[1] / w[0]).ln()).collect();
    if log_returns.len() < 2 {
        return Ok(json!({ "hv": 0.0, "kurtosis": 0.0, "skewness": 0.0 }));
    }
    let hv = stdev_sample(&log_returns) * (trading_days as f64).sqrt();
    let m = mean(&log_returns);
    let n = log_returns.len() as f64;
    let m2: f64 = log_returns.iter().map(|&r| (r - m).powi(2)).sum::<f64>() / n;
    let m3: f64 = log_returns.iter().map(|&r| (r - m).powi(3)).sum::<f64>() / n;
    let m4: f64 = log_returns.iter().map(|&r| (r - m).powi(4)).sum::<f64>() / n;
    let skew = if m2 > 0.0 {
        m3 / m2.powf(1.5)
    } else {
        f64::NAN
    };
    let kurt = if m2 > 0.0 {
        m4 / (m2 * m2) - 3.0
    } else {
        f64::NAN
    };
    Ok(json!({
        "hv": py_round(hv.max(0.0), 4),
        "kurtosis": py_round(kurt, 4),
        "skewness": py_round(skew, 4),
    }))
}

/// Port of `detect_support_resistance` (`app/domains/quant/domain/indicators.py:639`).
pub fn detect_support_resistance(
    closes: Vec<f64>,
    order: i64,
    n_levels: i64,
) -> Result<serde_json::Value, String> {
    let ord = order.max(1) as usize;
    let n_lvl = n_levels.max(0) as usize;
    if closes.len() < 2 * ord + 1 {
        return Ok(json!({ "supports": [], "resistances": [] }));
    }
    let current = *closes.last().unwrap_or(&0.0);
    let mut resistances = Vec::new();
    let mut supports = Vec::new();
    for i in ord..(closes.len() - ord) {
        let v = closes[i];
        let is_max = (1..=ord).all(|k| v > closes[i - k] && v > closes[i + k]);
        let is_min = (1..=ord).all(|k| v < closes[i - k] && v < closes[i + k]);
        if is_max && v > current {
            resistances.push(v);
        }
        if is_min && v < current {
            supports.push(v);
        }
    }
    resistances.sort_by(f64::total_cmp);
    resistances.truncate(n_lvl);
    supports.sort_by(|a, b| b.total_cmp(a));
    supports.truncate(n_lvl);
    let r_out: Vec<f64> = resistances.into_iter().map(|r| py_round(r, 2)).collect();
    let s_out: Vec<f64> = supports.into_iter().map(|s| py_round(s, 2)).collect();
    Ok(json!({ "supports": s_out, "resistances": r_out }))
}

/// Port of `detect_market_regime_gmm` (`app/domains/quant/domain/indicators.py:684`).
pub fn detect_market_regime_gmm(
    closes: Vec<f64>,
    window: i64,
    n_regimes: i64,
) -> Result<serde_json::Value, String> {
    let default = json!({
        "regime": "RANGING",
        "regime_probabilities": { "TRENDING": 0.0, "RANGING": 1.0, "VOLATILE": 0.0 },
        "current_regime_confidence": 1.0,
    });
    let n = (window.max(0) as usize).min(closes.len());
    if n < 15 {
        return Ok(default);
    }
    let series = &closes[closes.len() - n..];
    let mut log_returns = Vec::new();
    for w in series.windows(2) {
        if w[1] > 0.0 && w[0] > 0.0 {
            log_returns.push((w[1] / w[0]).ln());
        }
    }
    if log_returns.len() < 10 {
        return Ok(default);
    }
    let n_comp = (n_regimes.max(1) as usize).min(log_returns.len() / 5);
    if n_comp < 2 {
        return Ok(default);
    }

    // 1D EM Gaussian Mixture with deterministic quantile initialization
    let mut sorted = log_returns.clone();
    sorted.sort_by(f64::total_cmp);
    let mut means = Vec::with_capacity(n_comp);
    let global_var = pstdev(&log_returns).powi(2).max(1e-8);
    let mut vars = vec![global_var; n_comp];
    let mut weights = vec![1.0 / (n_comp as f64); n_comp];
    for k in 0..n_comp {
        let q = ((k as f64) + 0.5) / (n_comp as f64) * 100.0;
        means.push(percentile_linear(&sorted, q));
    }

    let m = log_returns.len();
    let mut resp = vec![vec![0.0_f64; n_comp]; m];
    for _ in 0..100 {
        for (i, &x) in log_returns.iter().enumerate() {
            let mut sum_p = 0.0;
            for k in 0..n_comp {
                let v = vars[k].max(1e-6);
                let diff = x - means[k];
                let pdf = (-0.5 * diff * diff / v).exp() / (2.0 * std::f64::consts::PI * v).sqrt();
                resp[i][k] = weights[k] * pdf;
                sum_p += resp[i][k];
            }
            if sum_p > 0.0 {
                for slot in resp[i].iter_mut().take(n_comp) {
                    *slot /= sum_p;
                }
            } else {
                for slot in resp[i].iter_mut().take(n_comp) {
                    *slot = 1.0 / (n_comp as f64);
                }
            }
        }
        for k in 0..n_comp {
            let nk: f64 = resp.iter().map(|r| r[k]).sum();
            if nk > 1e-12 {
                weights[k] = nk / (m as f64);
                means[k] = resp
                    .iter()
                    .zip(log_returns.iter())
                    .map(|(r, &x)| r[k] * x)
                    .sum::<f64>()
                    / nk;
                vars[k] = (resp
                    .iter()
                    .zip(log_returns.iter())
                    .map(|(r, &x)| r[k] * (x - means[k]).powi(2))
                    .sum::<f64>()
                    / nk)
                    .max(1e-6);
            }
        }
    }

    let mut order: Vec<usize> = (0..n_comp).collect();
    order.sort_by(|&a, &b| vars[a].total_cmp(&vars[b]));
    let mut regime_map = vec!["RANGING"; n_comp];
    if order.len() >= 3 {
        regime_map[order[0]] = "RANGING";
        regime_map[order[order.len() - 1]] = "VOLATILE";
        let mid_idx = order[1];
        regime_map[mid_idx] = if means[mid_idx].abs() > 0.001 {
            "TRENDING"
        } else {
            "RANGING"
        };
    } else if order.len() == 2 {
        regime_map[order[0]] = "RANGING";
        regime_map[order[1]] = "VOLATILE";
    }

    let last_x = *log_returns.last().unwrap_or(&0.0);
    let mut proba = vec![0.0_f64; n_comp];
    let mut sum_p = 0.0;
    for k in 0..n_comp {
        let v = vars[k].max(1e-6);
        let diff = last_x - means[k];
        proba[k] =
            weights[k] * (-0.5 * diff * diff / v).exp() / (2.0 * std::f64::consts::PI * v).sqrt();
        sum_p += proba[k];
    }
    if sum_p > 0.0 {
        for p in &mut proba {
            *p /= sum_p;
        }
    }
    let mut best_k = 0;
    let mut max_p = -1.0;
    for (k, &p) in proba.iter().enumerate() {
        if p > max_p {
            max_p = p;
            best_k = k;
        }
    }
    let current_regime = regime_map[best_k];
    let mut p_trend = 0.0;
    let mut p_range = 0.0;
    let mut p_vol = 0.0;
    for (k, &rname) in regime_map.iter().enumerate() {
        match rname {
            "TRENDING" => p_trend += proba[k],
            "VOLATILE" => p_vol += proba[k],
            _ => p_range += proba[k],
        }
    }
    Ok(json!({
        "regime": current_regime,
        "regime_probabilities": {
            "TRENDING": py_round(p_trend, 4),
            "RANGING": py_round(p_range, 4),
            "VOLATILE": py_round(p_vol, 4),
        },
        "current_regime_confidence": py_round(max_p.max(0.0), 4),
    }))
}

/// Port of `compute_adf_stationarity` (`app/domains/quant/domain/indicators.py:782`).
pub fn compute_adf_stationarity(
    basis_series: Vec<f64>,
    significance_level: f64,
    min_observations: i64,
) -> Result<serde_json::Value, String> {
    let min_req = 4_i64.max(min_observations) as usize;
    if basis_series.len() < min_req {
        return Ok(json!({
            "adf_statistic": serde_json::Value::Null,
            "p_value": 1.0,
            "stationary": false,
            "error": "insufficient_data",
        }));
    }
    let mut min_v = f64::INFINITY;
    let mut max_v = f64::NEG_INFINITY;
    for &v in &basis_series {
        if !v.is_finite() {
            return Ok(json!({
                "adf_statistic": serde_json::Value::Null,
                "p_value": 1.0,
                "stationary": false,
                "error": "invalid_or_constant_data",
            }));
        }
        min_v = min_v.min(v);
        max_v = max_v.max(v);
    }
    let ptp = max_v - min_v;
    if ptp.is_nan() || ptp <= 1e-12 {
        return Ok(json!({
            "adf_statistic": serde_json::Value::Null,
            "p_value": 1.0,
            "stationary": false,
            "error": "invalid_or_constant_data",
        }));
    }
    match adfuller_c_aic(&basis_series) {
        Ok((stat, pval)) if stat.is_finite() && pval.is_finite() => Ok(json!({
            "adf_statistic": stat,
            "p_value": pval,
            "stationary": pval < significance_level,
            "error": serde_json::Value::Null,
        })),
        Ok(_) => Ok(json!({
            "adf_statistic": serde_json::Value::Null,
            "p_value": 1.0,
            "stationary": false,
            "error": "non_finite_test_result",
        })),
        Err(e) => Ok(json!({
            "adf_statistic": serde_json::Value::Null,
            "p_value": 1.0,
            "stationary": false,
            "error": e,
        })),
    }
}

fn adfuller_c_aic(x: &[f64]) -> Result<(f64, f64), String> {
    let nobs_total = x.len();
    let maxlag_schwert = (12.0 * ((nobs_total as f64) / 100.0).powf(0.25)).ceil() as isize;
    let maxlag_limit = (nobs_total as isize) / 2 - 2;
    let maxlag_i = maxlag_schwert.min(maxlag_limit);
    if maxlag_i < 0 {
        return Err("adf_failed: ValueError".to_string());
    }
    let maxlag = maxlag_i as usize;
    let xdiff: Vec<f64> = x.windows(2).map(|w| w[1] - w[0]).collect();
    let nobs_ic = xdiff.len() - maxlag;
    let max_cols = 2 + maxlag;
    let mut full_rhs = vec![0.0_f64; nobs_ic * max_cols];
    for r in 0..nobs_ic {
        let off = r * max_cols;
        full_rhs[off] = 1.0;
        full_rhs[off + 1] = x[maxlag + r];
        for j in 1..=maxlag {
            full_rhs[off + 1 + j] = xdiff[maxlag + r - j];
        }
    }
    let y_ic = &xdiff[maxlag..maxlag + nobs_ic];
    let mut best_aic = f64::INFINITY;
    let mut best_lag = 0_usize;
    let mut found = false;
    for lag in 0..=maxlag {
        let ncols = 2 + lag;
        let mut x_sub = Vec::with_capacity(nobs_ic * ncols);
        for r in 0..nobs_ic {
            let off = r * max_cols;
            x_sub.extend_from_slice(&full_rhs[off..off + ncols]);
        }
        let (rank, ssr, _) = ols_fit_svd(&x_sub, nobs_ic, ncols, y_ic)?;
        let n = nobs_ic as f64;
        let n2 = n / 2.0;
        let llf = -n2 * (2.0 * std::f64::consts::PI).ln() - n2 * (ssr / n).ln() - n2;
        let aic = -2.0 * llf + 2.0 * (rank as f64);
        if !found || aic < best_aic {
            best_aic = aic;
            best_lag = lag;
            found = true;
        }
    }
    let usedlag = best_lag;
    let nobs_final = xdiff.len() - usedlag;
    let final_cols = usedlag + 2;
    let mut x_final = vec![0.0_f64; nobs_final * final_cols];
    for r in 0..nobs_final {
        let off = r * final_cols;
        x_final[off] = x[usedlag + r];
        for j in 1..=usedlag {
            x_final[off + j] = xdiff[usedlag + r - j];
        }
        x_final[off + usedlag + 1] = 1.0;
    }
    let y_final = &xdiff[usedlag..usedlag + nobs_final];
    let (_, _, t0) = ols_fit_svd(&x_final, nobs_final, final_cols, y_final)?;
    let pval = mackinnon_p_c(t0);
    Ok((t0, pval))
}

fn ols_fit_svd(x: &[f64], m: usize, n: usize, y: &[f64]) -> Result<(usize, f64, f64), String> {
    if m == 0 || n == 0 || y.len() != m || x.len() != m * n {
        return Err("adf_failed: ValueError".to_string());
    }
    let mut u_cols = vec![vec![0.0_f64; m]; n];
    for (r, row) in x.chunks_exact(n).enumerate() {
        for (c, &val) in row.iter().enumerate() {
            u_cols[c][r] = val;
        }
    }
    let mut v_cols = vec![vec![0.0_f64; n]; n];
    for (j, col) in v_cols.iter_mut().enumerate() {
        col[j] = 1.0;
    }
    for _ in 0..60 {
        let mut converged = true;
        for p in 0..n {
            for q in (p + 1)..n {
                let mut app = 0.0;
                let mut aqq = 0.0;
                let mut apq = 0.0;
                for (&vp, &vq) in u_cols[p].iter().zip(u_cols[q].iter()) {
                    app += vp * vp;
                    aqq += vq * vq;
                    apq += vp * vq;
                }
                if apq.abs() <= 1e-15 * (app * aqq).sqrt() {
                    continue;
                }
                converged = false;
                let tau = (aqq - app) / (2.0 * apq);
                let t = if tau >= 0.0 {
                    1.0 / (tau + (1.0 + tau * tau).sqrt())
                } else {
                    -1.0 / (-tau + (1.0 + tau * tau).sqrt())
                };
                let c = 1.0 / (1.0 + t * t).sqrt();
                let s = t * c;
                let (left, right) = u_cols.split_at_mut(q);
                for (vp, vq) in left[p].iter_mut().zip(right[0].iter_mut()) {
                    let (op, oq) = (*vp, *vq);
                    *vp = c * op - s * oq;
                    *vq = s * op + c * oq;
                }
                let (vl, vr) = v_cols.split_at_mut(q);
                for (vp, vq) in vl[p].iter_mut().zip(vr[0].iter_mut()) {
                    let (op, oq) = (*vp, *vq);
                    *vp = c * op - s * oq;
                    *vq = s * op + c * oq;
                }
            }
        }
        if converged {
            break;
        }
    }
    let mut s_vals = vec![0.0; n];
    let mut max_s = 0.0_f64;
    for (j, col) in u_cols.iter().enumerate() {
        let s = col.iter().map(|&v| v * v).sum::<f64>().sqrt();
        s_vals[j] = s;
        max_s = max_s.max(s);
    }
    let cutoff = (m.max(n) as f64) * f64::EPSILON * max_s;
    let mut rank = 0;
    let mut beta = vec![0.0; n];
    let mut norm_cov_00 = 0.0;
    for j in 0..n {
        let s = s_vals[j];
        if s > cutoff {
            rank += 1;
            let u_dot_y: f64 = u_cols[j]
                .iter()
                .zip(y.iter())
                .map(|(&u, &yv)| (u / s) * yv)
                .sum();
            let coeff = u_dot_y / s;
            for (b, &v) in beta.iter_mut().zip(v_cols[j].iter()) {
                *b += coeff * v;
            }
            let v0 = v_cols[j][0];
            norm_cov_00 += (v0 / s) * (v0 / s);
        }
    }
    let mut ssr = 0.0;
    for (row, &yv) in x.chunks_exact(n).zip(y.iter()) {
        let pred: f64 = row.iter().zip(beta.iter()).map(|(&xv, &bv)| xv * bv).sum();
        let res = yv - pred;
        ssr += res * res;
    }
    let df_resid = m.saturating_sub(rank);
    let t0 = if df_resid == 0 {
        f64::NAN
    } else {
        beta[0] / (norm_cov_00 * ssr / (df_resid as f64)).sqrt()
    };
    Ok((rank, ssr, t0))
}

fn mackinnon_p_c(teststat: f64) -> f64 {
    if teststat > 2.74 {
        return 1.0;
    }
    if teststat < -18.83 {
        return 0.0;
    }
    let z = if teststat <= -1.61 {
        2.1659 + teststat * (1.4412 + teststat * 0.038269)
    } else {
        1.7339 + teststat * (0.93202 + teststat * (-0.12745 + teststat * (-0.010368)))
    };
    0.5 * erfc_cody(-z * std::f64::consts::FRAC_1_SQRT_2)
}

#[allow(clippy::excessive_precision)]
fn erfc_cody(x: f64) -> f64 {
    if x.is_nan() {
        return f64::NAN;
    }
    let y = x.abs();
    if y <= 0.46875 {
        const A: [f64; 5] = [
            3.16112374387056560e00,
            1.13864154151050156e02,
            3.77485237685302021e02,
            3.20937758913846947e03,
            1.85777706184603153e-01,
        ];
        const B: [f64; 4] = [
            2.36012909523441209e01,
            2.44024637934444173e02,
            1.28261652607737228e03,
            2.84423683343917062e03,
        ];
        let ysq = y * y;
        let xnum = (((A[4] * ysq + A[0]) * ysq + A[1]) * ysq + A[2]) * ysq + A[3];
        let xden = (((ysq + B[0]) * ysq + B[1]) * ysq + B[2]) * ysq + B[3];
        return 1.0 - x * (xnum / xden);
    }
    let z = if y <= 4.0 {
        const C: [f64; 9] = [
            5.64188496988670089e-01,
            8.88314979438837594e00,
            6.61191906371416295e01,
            2.98635138197400131e02,
            8.81952221241769090e02,
            1.71204761263407058e03,
            2.05107837782607147e03,
            1.23033935479799725e03,
            2.15311535474403846e-08,
        ];
        const D: [f64; 8] = [
            1.57449261107098347e01,
            1.17693950891312499e02,
            5.37181101862009858e02,
            1.62138957456669019e03,
            3.29079923573345963e03,
            4.36261909014324716e03,
            3.43936767414372164e03,
            1.23033935480374942e03,
        ];
        let xnum = (((((((C[8] * y + C[0]) * y + C[1]) * y + C[2]) * y + C[3]) * y + C[4]) * y
            + C[5])
            * y
            + C[6])
            * y
            + C[7];
        let xden = (((((((y + D[0]) * y + D[1]) * y + D[2]) * y + D[3]) * y + D[4]) * y + D[5])
            * y
            + D[6])
            * y
            + D[7];
        let ysq = (y * 16.0).trunc() / 16.0;
        let del = (y - ysq) * (y + ysq);
        (-ysq * ysq).exp() * (-del).exp() * (xnum / xden)
    } else if y >= 27.0 {
        0.0
    } else {
        const P: [f64; 6] = [
            3.05326634961232344e-01,
            3.60344899949804439e-01,
            1.25781726111229246e-01,
            1.60837851487422766e-02,
            6.58749161529837803e-04,
            1.63153871373020978e-02,
        ];
        const Q: [f64; 5] = [
            2.56852019228982232e00,
            1.87295284992346047e00,
            5.27905102951428412e-01,
            6.05183413124413191e-02,
            2.33520497626869185e-03,
        ];
        let ysq = 1.0 / (y * y);
        let xnum = ((((P[5] * ysq + P[0]) * ysq + P[1]) * ysq + P[2]) * ysq + P[3]) * ysq + P[4];
        let xden = ((((ysq + Q[0]) * ysq + Q[1]) * ysq + Q[2]) * ysq + Q[3]) * ysq + Q[4];
        let res = (0.5 * std::f64::consts::FRAC_2_SQRT_PI - ysq * (xnum / xden)) / y;
        let ysq_t = (y * 16.0).trunc() / 16.0;
        let del = (y - ysq_t) * (y + ysq_t);
        (-ysq_t * ysq_t).exp() * (-del).exp() * res
    };
    if x < 0.0 { 2.0 - z } else { z }
}

/// Port of `compute_garch_volatility` (`app/domains/quant/domain/indicators.py:820`).
pub fn compute_garch_volatility(
    returns: Vec<f64>,
    trading_days: i64,
    min_observations: i64,
) -> Result<serde_json::Value, String> {
    let valid: Vec<f64> = returns.into_iter().filter(|v| v.is_finite()).collect();
    let enough_data = valid.len() >= (3_i64.max(min_observations) as usize);
    let valid_input = enough_data && trading_days > 0 && valid.iter().all(|v| v.abs() < 1e6);

    let historical_fallback = |err: &str| {
        let mut hv = if valid.len() >= 2 && trading_days > 0 {
            stdev_sample(&valid) * (trading_days as f64).sqrt()
        } else {
            0.0
        };
        if !hv.is_finite() {
            hv = 0.0;
        }
        json!({
            "volatility": hv,
            "method": "historical_fallback",
            "fallback": true,
            "error": err,
        })
    };

    if !valid_input {
        return Ok(historical_fallback("invalid_or_insufficient_returns"));
    }

    // Simple GARCH(1,1) quasi-MLE via coordinate search on (omega, alpha, beta)
    let scaled: Vec<f64> = valid.iter().map(|&v| v * 100.0).collect();
    let mu = mean(&scaled);
    let eps2: Vec<f64> = scaled.iter().map(|&v| (v - mu) * (v - mu)).collect();
    let var0 = mean(&eps2).max(1e-6);

    let eval_nll = |alpha: f64, beta: f64| -> (f64, f64) {
        let omega = var0 * (1.0 - alpha - beta).max(1e-4);
        let mut h = var0;
        let mut nll = 0.0;
        for &e2 in &eps2 {
            nll += 0.5 * (h.ln() + e2 / h);
            h = (omega + alpha * e2 + beta * h).max(1e-8);
        }
        (nll, h)
    };

    let mut best_nll = f64::INFINITY;
    let mut best_h = var0;
    for a_i in 1..=20 {
        let alpha = (a_i as f64) * 0.02;
        for b_i in 1..=45 {
            let beta = (b_i as f64) * 0.02;
            if alpha + beta >= 0.995 {
                continue;
            }
            let (nll, h) = eval_nll(alpha, beta);
            if nll < best_nll {
                best_nll = nll;
                best_h = h;
            }
        }
    }

    let vol = best_h.sqrt() / 100.0 * (trading_days as f64).sqrt();
    if !vol.is_finite() || vol < 0.0 {
        return Ok(historical_fallback("garch_invalid_forecast"));
    }
    Ok(json!({
        "volatility": vol,
        "method": "garch_t",
        "fallback": false,
        "error": serde_json::Value::Null,
    }))
}

/// Port of `compute_basis_zscore_scipy` (`app/domains/quant/domain/indicators.py:877`).
pub fn compute_basis_zscore_scipy(
    futures_price: f64,
    spot_index_price: f64,
    historical_basis: serde_json::Value,
) -> Result<serde_json::Value, String> {
    let historical_basis: Option<Vec<f64>> = historical_basis
        .as_array()
        .map(|a| a.iter().filter_map(|v| v.as_f64()).collect());
    let basis = futures_price - spot_index_price;
    let Some(hist) = historical_basis else {
        return Ok(json!({
            "basis": py_round(basis, 2),
            "z_score": py_round((basis / 5.0).clamp(-3.0, 3.0), 4),
            "ci_lower": serde_json::Value::Null,
            "ci_upper": serde_json::Value::Null,
            "p_value": serde_json::Value::Null,
            "mean_reverting": false,
        }));
    };
    if hist.len() < 5 {
        return Ok(json!({
            "basis": py_round(basis, 2),
            "z_score": py_round((basis / 5.0).clamp(-3.0, 3.0), 4),
            "ci_lower": serde_json::Value::Null,
            "ci_upper": serde_json::Value::Null,
            "p_value": serde_json::Value::Null,
            "mean_reverting": false,
        }));
    }
    let n = hist.len() as f64;
    let mean_val = mean(&hist);
    let std_val = stdev_sample(&hist);
    if std_val < 1e-9 {
        return Ok(json!({
            "basis": py_round(basis, 2),
            "z_score": 0.0,
            "ci_lower": py_round(mean_val, 2),
            "ci_upper": py_round(mean_val, 2),
            "p_value": 1.0,
            "mean_reverting": false,
        }));
    }
    let z = (basis - mean_val) / std_val;
    let z_clipped = py_round(z.clamp(-5.0, 5.0), 4);
    let se = std_val / n.sqrt();
    let df = n - 1.0;
    let t_crit = student_t_ppf(0.975, df);
    let ci_lower = py_round(mean_val - t_crit * se, 2);
    let ci_upper = py_round(mean_val + t_crit * se, 2);
    let t_stat = (basis - mean_val) / se.max(1e-9);
    let p_value = py_round(2.0 * student_t_sf(t_stat.abs(), df), 6);
    let mean_reverting = basis < ci_lower || basis > ci_upper;
    Ok(json!({
        "basis": py_round(basis, 2),
        "z_score": z_clipped,
        "ci_lower": ci_lower,
        "ci_upper": ci_upper,
        "p_value": p_value,
        "mean_reverting": mean_reverting,
    }))
}

/// Port of `simulate_t1_qmc_sobol` (`app/domains/quant/domain/indicators.py:954`).
pub fn simulate_t1_qmc_sobol(
    current_price: f64,
    conditional_vol: f64,
    drift: f64,
    degrees_of_freedom: f64,
    n_paths: i64,
    price_limit_pct: f64,
) -> Result<serde_json::Value, String> {
    if current_price <= 0.0 {
        return Ok(json!({
            "p10": 0.0,
            "p50": 0.0,
            "p90": 0.0,
            "expected_price": 0.0,
            "n_paths": n_paths,
            "method": "QMC_SOBOL_STUDENT_T",
        }));
    }
    let m = (n_paths.max(1) as f64).log2().floor() as usize;
    let count = 1_usize << m.min(16);
    let mut prices = Vec::with_capacity(count);
    let daily_vol = conditional_vol / 250.0_f64.sqrt();
    let scale_t = if degrees_of_freedom > 2.0 {
        ((degrees_of_freedom - 2.0) / degrees_of_freedom).sqrt()
    } else {
        1.0
    };
    // Deterministic 1D Van der Corput (Sobol base-2) sequence
    for i in 0..count {
        let u = ((i as u32).reverse_bits() as f64) / (u32::MAX as f64 + 1.0);
        let u_clamped = u.clamp(1e-6, 1.0 - 1e-6);
        let shock = student_t_ppf(u_clamped, degrees_of_freedom) * scale_t;
        let ret = (drift + shock * daily_vol).clamp(-price_limit_pct, price_limit_pct);
        prices.push(current_price * ret.exp());
    }
    let exp_price = mean(&prices);
    prices.sort_by(f64::total_cmp);
    Ok(json!({
        "p10": percentile_linear(&prices, 10.0),
        "p50": percentile_linear(&prices, 50.0),
        "p90": percentile_linear(&prices, 90.0),
        "expected_price": exp_price,
        "n_paths": n_paths,
        "method": "QMC_SOBOL_STUDENT_T",
    }))
}

/// Port of `predict_atc_lgbm` (`app/domains/quant/domain/indicators.py:995`).
pub fn predict_atc_lgbm(
    current_price: f64,
    basis_zscore: f64,
    order_imbalance: f64,
    fii_net_flow: f64,
    vwap_diff: f64,
    volatility: f64,
    price_limit_pct: f64,
) -> Result<serde_json::Value, String> {
    if current_price <= 0.0 {
        return Ok(json!({
            "expected_delta": 0.0,
            "projected_price": 0.0,
            "direction_bias": "NEUTRAL",
            "transition_score": 0.0,
            "confidence": 0.0,
            "model_type": "INVALID_INPUT",
        }));
    }
    let max_delta = current_price * price_limit_pct;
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
    Ok(json!({
        "expected_delta": py_round(expected_delta, 2),
        "projected_price": projected_price,
        "direction_bias": direction_bias,
        "transition_score": py_round((expected_delta / 3.0).clamp(-1.0, 1.0), 4),
        "confidence": py_round(confidence, 4),
        "model_type": "NONLINEAR_HEURISTIC",
    }))
}

/// Port of `simulate_monte_carlo_scipy` (`app/domains/quant/domain/indicators.py:1050`).
pub fn simulate_monte_carlo_scipy(
    current_price: f64,
    volatility: f64,
    n_simulations: i64,
    seed: i64,
    n_steps: i64,
) -> Result<serde_json::Value, String> {
    if current_price <= 0.0 {
        return Ok(json!({
            "p05": 0.0,
            "p50": 0.0,
            "p95": 0.0,
            "mc_max_drawdown_p50": 0.0,
            "var_95": 0.0,
            "cvar_95": 0.0,
        }));
    }
    let effective_vol = (if volatility > 0.0 { volatility } else { 0.20 }).clamp(0.05, 0.60);
    let steps = n_steps.max(1) as usize;
    let sims = n_simulations.max(1) as usize;
    let dt = 1.0 / 252.0 / (steps as f64);
    let mu_step = (-0.5 * effective_vol * effective_vol) * dt;
    let vol_step = effective_vol * dt.sqrt();
    let floor_limit = current_price * 0.93;
    let ceiling_limit = current_price * 1.07;

    // SplitMix64 + Box-Muller deterministic normal generator
    let mut state = (seed as u64).wrapping_add(0x9E37_79B9_7F4A_7C15);
    let mut next_u = || -> f64 {
        state = state.wrapping_add(0x9E37_79B9_7F4A_7C15);
        let mut z = state;
        z = (z ^ (z >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
        z = (z ^ (z >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
        z ^= z >> 31;
        ((z >> 11) as f64 + 0.5) / ((1_u64 << 53) as f64)
    };

    let mut final_prices = Vec::with_capacity(sims);
    let mut max_drawdowns = Vec::with_capacity(sims);
    for _ in 0..sims {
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
            let dd = if running_max > 0.0 {
                (running_max - price) / running_max
            } else {
                0.0
            };
            if dd > max_dd {
                max_dd = dd;
            }
        }
        final_prices.push(price);
        max_drawdowns.push(max_dd);
    }

    let mut returns: Vec<f64> = final_prices
        .iter()
        .map(|&p| (p - current_price) / current_price)
        .collect();
    final_prices.sort_by(f64::total_cmp);
    max_drawdowns.sort_by(f64::total_cmp);
    returns.sort_by(f64::total_cmp);

    let p05 = percentile_linear(&final_prices, 5.0);
    let p50 = percentile_linear(&final_prices, 50.0);
    let p95 = percentile_linear(&final_prices, 95.0);
    let dd_p50 = percentile_linear(&max_drawdowns, 50.0);
    let var_95 = percentile_linear(&returns, 5.0);
    let tail: Vec<f64> = returns.iter().copied().filter(|&r| r <= var_95).collect();
    let cvar_95 = if tail.is_empty() { var_95 } else { mean(&tail) };

    Ok(json!({
        "p05": py_round(p05, 2),
        "p50": py_round(p50, 2),
        "p95": py_round(p95, 2),
        "mc_max_drawdown_p50": py_round(dd_p50 * 100.0, 4),
        "var_95": py_round(var_95 * 100.0, 4),
        "cvar_95": py_round(cvar_95 * 100.0, 4),
    }))
}

/// Port of `compute_t2_pressure_scipy` (`app/domains/quant/domain/indicators.py:1166`).
pub fn compute_t2_pressure_scipy(
    daily_volumes: Vec<f64>,
    baseline_ma_window: i64,
) -> Result<serde_json::Value, String> {
    if daily_volumes.len() < 3 {
        return Ok(json!({ "pressure": 0.0, "z_volume": 0.0, "p_spike": 1.0 }));
    }
    let vol_t2 = daily_volumes[daily_volumes.len() - 2];
    let bw = baseline_ma_window.max(0) as usize;
    let end = daily_volumes.len() - 2;
    let start = end.saturating_sub(bw);
    let window = &daily_volumes[start..end];
    if window.is_empty() {
        return Ok(json!({ "pressure": 0.0, "z_volume": 0.0, "p_spike": 1.0 }));
    }
    let avg_vol = mean(window);
    if avg_vol <= 0.0 {
        return Ok(json!({ "pressure": 0.0, "z_volume": 0.0, "p_spike": 1.0 }));
    }
    let pressure_base = (vol_t2 / (avg_vol * 1.5)).min(1.0);
    let (z_vol, p_spike, pressure) = if window.len() >= 5 {
        let mean_w = mean(window);
        let mut std_w = stdev_sample(window);
        if std_w < 1e-9 {
            std_w = avg_vol * 0.3;
        }
        let zv = (vol_t2 - mean_w) / std_w;
        let df = (window.len() - 1) as f64;
        let ps = student_t_sf(zv.abs(), df);
        let pr = 0.70 * pressure_base + 0.30 * (1.0 - ps);
        (zv, ps, pr)
    } else {
        (0.0, 1.0, pressure_base)
    };
    Ok(json!({
        "pressure": py_round(pressure.clamp(0.0, 1.0), 4),
        "z_volume": py_round(z_vol, 4),
        "p_spike": py_round(p_spike, 6),
    }))
}

/// Port of `compute_engine_correlation` (`app/domains/quant/domain/indicators.py:1230`).
pub fn compute_engine_correlation(
    e1_history: Vec<f64>,
    e2_history: Vec<f64>,
    e3_history: Vec<f64>,
) -> Result<serde_json::Value, String> {
    let min_len = e1_history.len().min(e2_history.len()).min(e3_history.len());
    if min_len < 5 {
        return Ok(json!({ "corr_e1_e2": 0.0, "corr_e1_e3": 0.0, "corr_e2_e3": 0.0 }));
    }
    let e1 = &e1_history[e1_history.len() - min_len..];
    let e2 = &e2_history[e2_history.len() - min_len..];
    let e3 = &e3_history[e3_history.len() - min_len..];

    let safe_corr = |a: &[f64], b: &[f64]| -> f64 {
        let ma = mean(a);
        let mb = mean(b);
        let mut num = 0.0;
        let mut da2 = 0.0;
        let mut db2 = 0.0;
        for (&x, &y) in a.iter().zip(b.iter()) {
            let dx = x - ma;
            let dy = y - mb;
            num += dx * dy;
            da2 += dx * dx;
            db2 += dy * dy;
        }
        let denom = (da2 * db2).sqrt();
        if denom <= 0.0 {
            return 0.0;
        }
        let r = (num / denom).clamp(-1.0, 1.0);
        let df = (a.len() - 2) as f64;
        let p = if (1.0 - r * r) <= 1e-30 {
            0.0
        } else {
            let t_stat = r * (df / (1.0 - r * r)).sqrt();
            2.0 * student_t_sf(t_stat.abs(), df)
        };
        if p < 0.10 { py_round(r, 4) } else { 0.0 }
    };

    Ok(json!({
        "corr_e1_e2": safe_corr(e1, e2),
        "corr_e1_e3": safe_corr(e1, e3),
        "corr_e2_e3": safe_corr(e2, e3),
    }))
}

/// Port of `optimize_engine_weights_from_errors` (`app/domains/quant/domain/indicators.py:1272`).
pub fn optimize_engine_weights_from_errors(
    e1_errors: Vec<f64>,
    e2_errors: Vec<f64>,
    e3_errors: Vec<f64>,
    decay: f64,
) -> Result<serde_json::Value, String> {
    let weighted_mae = |errors: &[f64]| -> f64 {
        if errors.is_empty() {
            return 1.0;
        }
        let n = errors.len();
        let mut total_w = 0.0;
        let mut sum_we = 0.0;
        for (i, &e) in errors.iter().enumerate() {
            let w = decay.powi((n - 1 - i) as i32);
            total_w += w;
            sum_we += w * e.abs();
        }
        if total_w < 1e-9 {
            return 1.0;
        }
        sum_we / total_w
    };

    let mae1 = weighted_mae(&e1_errors).max(1e-6);
    let mae2 = weighted_mae(&e2_errors).max(1e-6);
    let mae3 = weighted_mae(&e3_errors).max(1e-6);
    let inv1 = 1.0 / mae1;
    let inv2 = 1.0 / mae2;
    let inv3 = 1.0 / mae3;
    let total = inv1 + inv2 + inv3;
    if !total.is_finite()
        || total <= 1e-9
        || !inv1.is_finite()
        || !inv2.is_finite()
        || !inv3.is_finite()
    {
        return Ok(json!({ "w1": 0.3333, "w2": 0.3333, "w3": 0.3334 }));
    }
    Ok(json!({
        "w1": py_round(inv1 / total, 4),
        "w2": py_round(inv2 / total, 4),
        "w3": py_round(inv3 / total, 4),
    }))
}
