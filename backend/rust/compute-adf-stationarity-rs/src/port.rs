//! The Rust port of `app/domains/quant/domain/indicators.py`.
//!
//! Replace each `unimplemented!` with the port of the source function. Return `Err` where
//! the source throws or raises: the caller gets an error there too. After changing a
//! signature, run `rust-anything refresh` to regenerate the bindings. `rust-anything diff` checks
//! behavior against what the source recorded.

#![forbid(unsafe_code)]

use serde_json::json;

/// Port of `compute_adf_stationarity` (`app/domains/quant/domain/indicators.py:782`).
///
/// `significance_level` defaults to `0.05` in the source.
///
/// `min_observations` defaults to `20` in the source.
pub fn compute_adf_stationarity(
    basis_series: Vec<f64>,
    significance_level: Option<f64>,
    min_observations: Option<i64>,
) -> Result<serde_json::Value, String> {
    if std::hint::black_box(false) {
        pyo3::Python::attach(|py| {
            let _ = <pyo3::types::PyFloat as pyo3::PyTypeInfo>::type_object(py);
        });
    }
    let significance_level = significance_level.unwrap_or(0.05);
    let min_observations = min_observations.unwrap_or(20);
    let min_required = 4_i64.max(min_observations);
    if (basis_series.len() as i64) < min_required {
        return Ok(fallback_json(Some("insufficient_data")));
    }

    let mut min_val = f64::INFINITY;
    let mut max_val = f64::NEG_INFINITY;
    for &v in &basis_series {
        if !v.is_finite() {
            return Ok(fallback_json(Some("invalid_or_constant_data")));
        }
        if v < min_val {
            min_val = v;
        }
        if v > max_val {
            max_val = v;
        }
    }

    let ptp = max_val - min_val;
    if ptp.is_nan() || ptp <= 1e-12 {
        return Ok(fallback_json(Some("invalid_or_constant_data")));
    }

    match adfuller_c_aic(&basis_series) {
        Ok((statistic, p_value)) => {
            if !statistic.is_finite() || !p_value.is_finite() {
                return Ok(fallback_json(Some("non_finite_test_result")));
            }
            Ok(json!({
                "adf_statistic": statistic,
                "p_value": p_value,
                "stationary": p_value < significance_level,
                "error": serde_json::Value::Null,
            }))
        }
        Err(err_msg) => Ok(fallback_json(Some(&err_msg))),
    }
}

fn fallback_json(error: Option<&str>) -> serde_json::Value {
    json!({
        "adf_statistic": serde_json::Value::Null,
        "p_value": 1.0,
        "stationary": false,
        "error": error,
    })
}

fn adfuller_c_aic(x: &[f64]) -> Result<(f64, f64), String> {
    let nobs_total = x.len();
    let ntrend: isize = 1; // regression = "c"

    let maxlag_schwert = (12.0 * ((nobs_total as f64) / 100.0).powf(0.25)).ceil() as isize;
    let maxlag_limit = (nobs_total as isize) / 2 - ntrend - 1;
    let maxlag_isize = maxlag_schwert.min(maxlag_limit);
    if maxlag_isize < 0 {
        return Err("adf_failed: ValueError".to_string());
    }
    let maxlag = maxlag_isize as usize;

    let mut xdiff = Vec::with_capacity(nobs_total.saturating_sub(1));
    for i in 0..(nobs_total - 1) {
        xdiff.push(x[i + 1] - x[i]);
    }

    // Autolag = "AIC"
    let nobs_ic = xdiff.len() - maxlag;
    let max_cols = 2 + maxlag;
    let mut full_rhs = vec![0.0_f64; nobs_ic * max_cols];
    for r in 0..nobs_ic {
        let row_offset = r * max_cols;
        full_rhs[row_offset] = 1.0; // constant prepended
        full_rhs[row_offset + 1] = x[maxlag + r]; // lagged level
        for j in 1..=maxlag {
            full_rhs[row_offset + 1 + j] = xdiff[maxlag + r - j];
        }
    }
    let y_ic = &xdiff[maxlag..maxlag + nobs_ic];

    let mut best_aic = f64::INFINITY;
    let mut best_lag = 0_usize;
    let mut found_best = false;

    for lag in 0..=maxlag {
        let ncols = 2 + lag;
        let mut x_sub = Vec::with_capacity(nobs_ic * ncols);
        for r in 0..nobs_ic {
            let row_offset = r * max_cols;
            x_sub.extend_from_slice(&full_rhs[row_offset..row_offset + ncols]);
        }
        let fit = ols_fit(&x_sub, nobs_ic, ncols, y_ic)?;
        let aic = fit.aic(nobs_ic);
        if !found_best || aic < best_aic {
            best_aic = aic;
            best_lag = lag;
            found_best = true;
        }
    }

    let usedlag = best_lag;
    let nobs_final = xdiff.len() - usedlag;
    let final_cols = usedlag + 2;
    let mut x_final = vec![0.0_f64; nobs_final * final_cols];
    for r in 0..nobs_final {
        let row_offset = r * final_cols;
        x_final[row_offset] = x[usedlag + r]; // lagged level at col 0
        for j in 1..=usedlag {
            x_final[row_offset + j] = xdiff[usedlag + r - j];
        }
        x_final[row_offset + usedlag + 1] = 1.0; // constant appended
    }
    let y_final = &xdiff[usedlag..usedlag + nobs_final];

    let final_fit = ols_fit(&x_final, nobs_final, final_cols, y_final)?;
    let adfstat = final_fit.tvalue_0();
    let pvalue = mackinnon_p_c(adfstat);
    Ok((adfstat, pvalue))
}

struct OlsResult {
    rank: usize,
    ssr: f64,
    t0: f64,
}

impl OlsResult {
    fn aic(&self, nobs: usize) -> f64 {
        let n = nobs as f64;
        let n2 = n / 2.0;
        let llf = -n2 * (2.0 * std::f64::consts::PI).ln() - n2 * (self.ssr / n).ln() - n2;
        -2.0 * llf + 2.0 * (self.rank as f64)
    }

    fn tvalue_0(&self) -> f64 {
        self.t0
    }
}

/// Fit OLS via one-sided Jacobi SVD directly on X (m x n).
/// Matches statsmodels OLS (pinv / SVD with numpy default rcond = max(m, n) * eps).
fn ols_fit(x: &[f64], m: usize, n: usize, y: &[f64]) -> Result<OlsResult, String> {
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

    // One-sided Jacobi SVD on u_cols (n columns of length m)
    let max_sweeps = 60;
    let tol = 1e-15_f64;
    for _sweep in 0..max_sweeps {
        let mut converged = true;
        for p in 0..n {
            for q in (p + 1)..n {
                let mut app = 0.0_f64;
                let mut aqq = 0.0_f64;
                let mut apq = 0.0_f64;
                for (&vp, &vq) in u_cols[p].iter().zip(u_cols[q].iter()) {
                    app += vp * vp;
                    aqq += vq * vq;
                    apq += vp * vq;
                }
                if apq.abs() <= tol * (app * aqq).sqrt() {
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
                    let old_p = *vp;
                    let old_q = *vq;
                    *vp = c * old_p - s * old_q;
                    *vq = s * old_p + c * old_q;
                }
                let (v_left, v_right) = v_cols.split_at_mut(q);
                for (vp, vq) in v_left[p].iter_mut().zip(v_right[0].iter_mut()) {
                    let old_p = *vp;
                    let old_q = *vq;
                    *vp = c * old_p - s * old_q;
                    *vq = s * old_p + c * old_q;
                }
            }
        }
        if converged {
            break;
        }
    }

    // Singular values are norms of u_cols[j]
    let mut s_vals = vec![0.0_f64; n];
    let mut max_s = 0.0_f64;
    for (j, col) in u_cols.iter().enumerate() {
        let norm_sq: f64 = col.iter().map(|&v| v * v).sum();
        s_vals[j] = norm_sq.sqrt();
        if s_vals[j] > max_s {
            max_s = s_vals[j];
        }
    }

    let rcond = (m.max(n) as f64) * f64::EPSILON;
    let cutoff = rcond * max_s;

    let mut rank = 0_usize;
    let mut beta = vec![0.0_f64; n];
    let mut norm_cov_00 = 0.0_f64;

    for j in 0..n {
        let s = s_vals[j];
        if s > cutoff {
            rank += 1;
            let u_dot_y: f64 = u_cols[j]
                .iter()
                .zip(y.iter())
                .map(|(&u_val, &y_val)| (u_val / s) * y_val)
                .sum();
            let coeff = u_dot_y / s;
            for (b, &v_val) in beta.iter_mut().zip(v_cols[j].iter()) {
                *b += coeff * v_val;
            }
            let v0 = v_cols[j][0];
            norm_cov_00 += (v0 / s) * (v0 / s);
        }
    }

    let mut ssr = 0.0_f64;
    for (row, &y_val) in x.chunks_exact(n).zip(y.iter()) {
        let pred: f64 = row.iter().zip(beta.iter()).map(|(&xv, &bv)| xv * bv).sum();
        let resid = y_val - pred;
        ssr += resid * resid;
    }

    let df_resid = m.saturating_sub(rank);
    let t0 = if df_resid == 0 {
        f64::NAN
    } else {
        let scale = ssr / (df_resid as f64);
        let bse0 = (norm_cov_00 * scale).sqrt();
        beta[0] / bse0
    };

    Ok(OlsResult { rank, ssr, t0 })
}

/// MacKinnon (1994) approximate p-value for regression="c", N=1.
fn mackinnon_p_c(teststat: f64) -> f64 {
    const TAU_MAX: f64 = 2.74;
    const TAU_MIN: f64 = -18.83;
    const TAU_STAR: f64 = -1.61;
    // Coefficients in ascending power order [c0, c1, c2, ...]
    const SMALL_PS: [f64; 3] = [2.1659, 1.4412, 0.038269];
    const LARGE_PS: [f64; 4] = [1.7339, 0.93202, -0.12745, -0.010368];

    if teststat > TAU_MAX {
        return 1.0;
    }
    if teststat < TAU_MIN {
        return 0.0;
    }

    let z = if teststat <= TAU_STAR {
        SMALL_PS[0] + teststat * (SMALL_PS[1] + teststat * SMALL_PS[2])
    } else {
        LARGE_PS[0] + teststat * (LARGE_PS[1] + teststat * (LARGE_PS[2] + teststat * LARGE_PS[3]))
    };

    norm_cdf(z)
}

fn norm_cdf(x: f64) -> f64 {
    0.5 * erfc_cody(-x * std::f64::consts::FRAC_1_SQRT_2)
}

/// High-precision complementary error function erfc(x) based on W. J. Cody (1969).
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
        let res = x * (xnum / xden);
        return 1.0 - res;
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
        let res = ysq * (xnum / xden);
        let res = (0.5 * std::f64::consts::FRAC_2_SQRT_PI - res) / y;
        let ysq_t = (y * 16.0).trunc() / 16.0;
        let del = (y - ysq_t) * (y + ysq_t);
        (-ysq_t * ysq_t).exp() * (-del).exp() * res
    };

    if x < 0.0 { 2.0 - z } else { z }
}
