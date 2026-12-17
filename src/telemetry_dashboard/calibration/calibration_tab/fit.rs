//! Fits (linear and polynomial), model selection and fit details.
use super::*;

pub(super) fn fit_line(xs: &[f64], ys: &[f64]) -> Result<(f64, f64), String> {
    let n = xs.len() as f64;
    let sx: f64 = xs.iter().sum();
    let sy: f64 = ys.iter().sum();
    let sxx: f64 = xs.iter().map(|x| x * x).sum();
    let sxy: f64 = xs.iter().zip(ys).map(|(x, y)| x * y).sum();
    let denom = n * sxx - sx * sx;
    if denom.abs() < 1e-18 {
        return Err("degenerate points for linear fit".to_string());
    }
    Ok(((n * sxy - sx * sy) / denom, (sy * sxx - sx * sxy) / denom))
}

pub(super) fn fit_line_through_zero(xs: &[f64], ys: &[f64]) -> Result<f64, String> {
    let denom: f64 = xs.iter().map(|x| x * x).sum();
    if denom.abs() < 1e-18 {
        return Err("degenerate points for linear-zero fit".to_string());
    }
    Ok(xs.iter().zip(ys).map(|(x, y)| x * y).sum::<f64>() / denom)
}

pub(super) fn solve_linear_system(
    mut a: Vec<Vec<f64>>,
    mut b: Vec<f64>,
) -> Result<Vec<f64>, String> {
    let n = a.len();
    if n == 0 || b.len() != n || a.iter().any(|row| row.len() != n) {
        return Err("invalid linear system dimensions".to_string());
    }
    for i in 0..n {
        let mut pivot = i;
        let mut max_abs = a[i][i].abs();
        for (r, row) in a.iter().enumerate().skip(i + 1) {
            if row[i].abs() > max_abs {
                max_abs = row[i].abs();
                pivot = r;
            }
        }
        if max_abs < 1e-18 {
            return Err("degenerate system".to_string());
        }
        if pivot != i {
            a.swap(i, pivot);
            b.swap(i, pivot);
        }
        let pivot_val = a[i][i];
        for item in a[i].iter_mut().skip(i) {
            *item /= pivot_val;
        }
        b[i] /= pivot_val;
        for r in 0..n {
            if r == i {
                continue;
            }
            let factor = a[r][i];
            if factor.abs() < 1e-18 {
                continue;
            }
            let pivot_tail = a[i][i..].to_vec();
            for (dest, pivot_entry) in a[r].iter_mut().skip(i).zip(pivot_tail.iter()) {
                *dest -= factor * *pivot_entry;
            }
            b[r] -= factor * b[i];
        }
    }
    Ok(b)
}

pub(super) fn fit_poly2(xs: &[f64], ys: &[f64]) -> Result<(f64, f64, f64), String> {
    let sx: f64 = xs.iter().sum();
    let sx2: f64 = xs.iter().map(|x| x * x).sum();
    let sx3: f64 = xs.iter().map(|x| x * x * x).sum();
    let sx4: f64 = xs.iter().map(|x| x * x * x * x).sum();
    let sy: f64 = ys.iter().sum();
    let sxy: f64 = xs.iter().zip(ys).map(|(x, y)| x * y).sum();
    let sx2y: f64 = xs.iter().zip(ys).map(|(x, y)| x * x * y).sum();
    let a = vec![
        vec![sx4, sx3, sx2],
        vec![sx3, sx2, sx],
        vec![sx2, sx, xs.len() as f64],
    ];
    let b = vec![sx2y, sxy, sy];
    let sol = solve_linear_system(a, b)?;
    Ok((sol[0], sol[1], sol[2]))
}

pub(super) fn fit_poly2_through_zero(xs: &[f64], ys: &[f64]) -> Result<(f64, f64), String> {
    let sx2: f64 = xs.iter().map(|x| x * x).sum();
    let sx3: f64 = xs.iter().map(|x| x * x * x).sum();
    let sx4: f64 = xs.iter().map(|x| x * x * x * x).sum();
    let sxy: f64 = xs.iter().zip(ys).map(|(x, y)| x * y).sum();
    let sx2y: f64 = xs.iter().zip(ys).map(|(x, y)| x * x * y).sum();
    let det = sx4 * sx2 - sx3 * sx3;
    if det.abs() < 1e-18 {
        return Err("degenerate points for poly2-zero fit".to_string());
    }
    Ok((
        (sx2y * sx2 - sxy * sx3) / det,
        (sx4 * sxy - sx3 * sx2y) / det,
    ))
}

pub(super) fn fit_poly3(xs: &[f64], ys: &[f64]) -> Result<(f64, f64, f64, f64), String> {
    let sx: f64 = xs.iter().sum();
    let sx2: f64 = xs.iter().map(|x| x * x).sum();
    let sx3: f64 = xs.iter().map(|x| x * x * x).sum();
    let sx4: f64 = xs.iter().map(|x| x * x * x * x).sum();
    let sx5: f64 = xs.iter().map(|x| x * x * x * x * x).sum();
    let sx6: f64 = xs.iter().map(|x| x * x * x * x * x * x).sum();
    let sy: f64 = ys.iter().sum();
    let sxy: f64 = xs.iter().zip(ys).map(|(x, y)| x * y).sum();
    let sx2y: f64 = xs.iter().zip(ys).map(|(x, y)| x * x * y).sum();
    let sx3y: f64 = xs.iter().zip(ys).map(|(x, y)| x * x * x * y).sum();
    let a = vec![
        vec![sx6, sx5, sx4, sx3],
        vec![sx5, sx4, sx3, sx2],
        vec![sx4, sx3, sx2, sx],
        vec![sx3, sx2, sx, xs.len() as f64],
    ];
    let b = vec![sx3y, sx2y, sxy, sy];
    let sol = solve_linear_system(a, b)?;
    Ok((sol[0], sol[1], sol[2], sol[3]))
}

pub(super) fn fit_poly3_through_zero(xs: &[f64], ys: &[f64]) -> Result<(f64, f64, f64), String> {
    let sx2: f64 = xs.iter().map(|x| x * x).sum();
    let sx3: f64 = xs.iter().map(|x| x * x * x).sum();
    let sx4: f64 = xs.iter().map(|x| x * x * x * x).sum();
    let sx5: f64 = xs.iter().map(|x| x * x * x * x * x).sum();
    let sx6: f64 = xs.iter().map(|x| x * x * x * x * x * x).sum();
    let sxy: f64 = xs.iter().zip(ys).map(|(x, y)| x * y).sum();
    let sx2y: f64 = xs.iter().zip(ys).map(|(x, y)| x * x * y).sum();
    let sx3y: f64 = xs.iter().zip(ys).map(|(x, y)| x * x * x * y).sum();
    let a = vec![
        vec![sx6, sx5, sx4],
        vec![sx5, sx4, sx3],
        vec![sx4, sx3, sx2],
    ];
    let b = vec![sx3y, sx2y, sxy];
    let sol = solve_linear_system(a, b)?;
    Ok((sol[0], sol[1], sol[2]))
}

pub(super) fn fit_poly_degree(xs: &[f64], ys: &[f64], degree: usize) -> Result<Vec<f64>, String> {
    if xs.len() <= degree {
        return Err(format!(
            "need at least {} points for poly{degree} fit",
            degree + 1
        ));
    }
    let n = degree + 1;
    let mut a = vec![vec![0.0; n]; n];
    let mut b = vec![0.0; n];
    for (row, row_values) in a.iter_mut().enumerate().take(n) {
        for (col, slot) in row_values.iter_mut().enumerate().take(n) {
            let power = (2 * degree).saturating_sub(row + col) as i32;
            *slot = xs.iter().map(|x| x.powi(power)).sum();
        }
        let power = degree.saturating_sub(row) as i32;
        b[row] = xs.iter().zip(ys).map(|(x, y)| x.powi(power) * y).sum();
    }
    solve_linear_system(a, b)
}

pub(super) fn fit_poly4(xs: &[f64], ys: &[f64]) -> Result<(f64, f64, f64, f64, f64), String> {
    let sol = fit_poly_degree(xs, ys, 4)?;
    Ok((sol[0], sol[1], sol[2], sol[3], sol[4]))
}

pub(super) fn fit_poly4_through_zero(
    xs: &[f64],
    ys: &[f64],
) -> Result<(f64, f64, f64, f64), String> {
    if xs.len() < 4 {
        return Err("need at least 4 points for poly4-zero fit".to_string());
    }
    let a = vec![
        vec![
            xs.iter().map(|x| x.powi(8)).sum(),
            xs.iter().map(|x| x.powi(7)).sum(),
            xs.iter().map(|x| x.powi(6)).sum(),
            xs.iter().map(|x| x.powi(5)).sum(),
        ],
        vec![
            xs.iter().map(|x| x.powi(7)).sum(),
            xs.iter().map(|x| x.powi(6)).sum(),
            xs.iter().map(|x| x.powi(5)).sum(),
            xs.iter().map(|x| x.powi(4)).sum(),
        ],
        vec![
            xs.iter().map(|x| x.powi(6)).sum(),
            xs.iter().map(|x| x.powi(5)).sum(),
            xs.iter().map(|x| x.powi(4)).sum(),
            xs.iter().map(|x| x.powi(3)).sum(),
        ],
        vec![
            xs.iter().map(|x| x.powi(5)).sum(),
            xs.iter().map(|x| x.powi(4)).sum(),
            xs.iter().map(|x| x.powi(3)).sum(),
            xs.iter().map(|x| x.powi(2)).sum(),
        ],
    ];
    let b = vec![
        xs.iter().zip(ys).map(|(x, y)| x.powi(4) * y).sum(),
        xs.iter().zip(ys).map(|(x, y)| x.powi(3) * y).sum(),
        xs.iter().zip(ys).map(|(x, y)| x.powi(2) * y).sum(),
        xs.iter().zip(ys).map(|(x, y)| x * y).sum(),
    ];
    let sol = solve_linear_system(a, b)?;
    Ok((sol[0], sol[1], sol[2], sol[3]))
}

pub(super) fn sse_line(xs: &[f64], ys: &[f64], m: f64, b: f64) -> f64 {
    xs.iter()
        .zip(ys)
        .map(|(x, y)| (y - (m * x + b)).powi(2))
        .sum()
}

pub(super) fn sse_poly2(xs: &[f64], ys: &[f64], a: f64, b: f64, c: f64) -> f64 {
    xs.iter()
        .zip(ys)
        .map(|(x, y)| (y - (a * x * x + b * x + c)).powi(2))
        .sum()
}

pub(super) fn sse_poly3(xs: &[f64], ys: &[f64], a: f64, b: f64, c: f64, d: f64) -> f64 {
    xs.iter()
        .zip(ys)
        .map(|(x, y)| (y - (a * x.powi(3) + b * x * x + c * x + d)).powi(2))
        .sum()
}

pub(super) fn sse_poly4(xs: &[f64], ys: &[f64], a: f64, b: f64, c: f64, d: f64, e0: f64) -> f64 {
    xs.iter()
        .zip(ys)
        .map(|(x, y)| (y - (a * x.powi(4) + b * x.powi(3) + c * x * x + d * x + e0)).powi(2))
        .sum()
}

pub(super) fn aic(sse: f64, n: usize, k: usize) -> f64 {
    if n == 0 {
        return f64::INFINITY;
    }
    let s = sse.max(1e-18);
    (n as f64) * (s / n as f64).ln() + 2.0 * (k as f64)
}

pub(super) fn local_refit_channel(
    cfg: &mut CalibrationFile,
    channel: &str,
    mode: &str,
) -> Result<(), String> {
    // The points keep the reference they have under the current fit.
    if let Some(slot) = cfg.channels.get_mut(channel) {
        stamp_points(slot);
    }
    let pts = points_for_channel_key(cfg, channel);
    if pts.len() < 2 {
        return Err("need at least 2 points".to_string());
    }
    let xs: Vec<f64> = pts.iter().map(|(x, _)| *x).collect();
    let ys: Vec<f64> = pts.iter().map(|(_, y)| *y).collect();
    let zero_hint = zero_raw_for_channel_key(cfg, channel)
        .map(|v| v as f64)
        .or_else(|| pts.iter().find(|(_, y)| y.abs() < 1e-9).map(|(x, _)| *x));
    let chosen = if mode == "best" {
        let mut candidates: Vec<(&str, f64)> = Vec::new();
        if let Ok((lin_m, lin_b)) = fit_line(&xs, &ys) {
            candidates.push(("linear", aic(sse_line(&xs, &ys, lin_m, lin_b), xs.len(), 2)));
        }
        if let Some(x0) = zero_hint {
            let xs_shift: Vec<f64> = xs.iter().map(|x| x - x0).collect();
            if let Ok(m) = fit_line_through_zero(&xs_shift, &ys) {
                candidates.push((
                    "linear_zero",
                    aic(sse_line(&xs_shift, &ys, m, 0.0), xs_shift.len(), 1),
                ));
            }
            if xs.len() >= 2
                && let Ok(v) = fit_poly2_through_zero(&xs_shift, &ys)
            {
                candidates.push((
                    "poly2_zero",
                    aic(sse_poly2(&xs_shift, &ys, v.0, v.1, 0.0), xs_shift.len(), 2),
                ));
            }
            if xs.len() >= 3
                && let Ok(v) = fit_poly3_through_zero(&xs_shift, &ys)
            {
                candidates.push((
                    "poly3_zero",
                    aic(
                        sse_poly3(&xs_shift, &ys, v.0, v.1, v.2, 0.0),
                        xs_shift.len(),
                        3,
                    ),
                ));
            }
            if xs.len() >= 4
                && let Ok(v) = fit_poly4_through_zero(&xs_shift, &ys)
            {
                candidates.push((
                    "poly4_zero",
                    aic(
                        sse_poly4(&xs_shift, &ys, v.0, v.1, v.2, v.3, 0.0),
                        xs_shift.len(),
                        4,
                    ),
                ));
            }
        }
        if xs.len() >= 3
            && let Ok(v) = fit_poly2(&xs, &ys)
        {
            candidates.push((
                "poly2",
                aic(sse_poly2(&xs, &ys, v.0, v.1, v.2), xs.len(), 3),
            ));
        }
        if xs.len() >= 4
            && let Ok(v) = fit_poly3(&xs, &ys)
        {
            candidates.push((
                "poly3",
                aic(sse_poly3(&xs, &ys, v.0, v.1, v.2, v.3), xs.len(), 4),
            ));
        }
        if xs.len() >= 5
            && let Ok(v) = fit_poly4(&xs, &ys)
        {
            candidates.push((
                "poly4",
                aic(sse_poly4(&xs, &ys, v.0, v.1, v.2, v.3, v.4), xs.len(), 5),
            ));
        }
        candidates
            .iter()
            .min_by(|a, b| a.1.total_cmp(&b.1))
            .map(|(m, _)| *m)
            .ok_or_else(|| "no fit candidates".to_string())?
    } else {
        mode
    };
    let channel_slot = cfg.channels.entry(channel.to_string()).or_default();
    match chosen {
        "linear" => {
            let (lin_m, lin_b) = fit_line(&xs, &ys)?;
            channel_slot.linear.m = Some(lin_m as f32);
            channel_slot.linear.b = Some(lin_b as f32);
            channel_slot.fit = Some(FitMeta {
                fit_type: Some("linear".to_string()),
                x0: None,
                ..FitMeta::default()
            });
        }
        "linear_zero" => {
            let x0 = zero_hint.ok_or_else(|| "linear_zero fit unavailable".to_string())?;
            let xs_shift: Vec<f64> = xs.iter().map(|x| x - x0).collect();
            let m = fit_line_through_zero(&xs_shift, &ys)?;
            channel_slot.linear.m = Some(m as f32);
            channel_slot.linear.b = Some((-m * x0) as f32);
            channel_slot.fit = Some(FitMeta {
                fit_type: Some("linear".to_string()),
                x0: Some(x0 as f32),
                ..FitMeta::default()
            });
        }
        "poly2" | "parabolic" | "quadratic" => {
            let (a, b, c) = fit_poly2(&xs, &ys)?;
            channel_slot.linear.m = Some(b as f32);
            channel_slot.linear.b = Some(c as f32);
            channel_slot.fit = Some(FitMeta {
                fit_type: Some("poly2".to_string()),
                a: Some(a as f32),
                b: Some(b as f32),
                c: Some(c as f32),
                ..FitMeta::default()
            });
        }
        "poly2_zero" | "parabolic_zero" | "quadratic_zero" => {
            let x0 = zero_hint.ok_or_else(|| "poly2_zero fit unavailable".to_string())?;
            let xs_shift: Vec<f64> = xs.iter().map(|x| x - x0).collect();
            let (a, b) = fit_poly2_through_zero(&xs_shift, &ys)?;
            let m_lin = a + b;
            channel_slot.linear.m = Some(m_lin as f32);
            channel_slot.linear.b = Some((-m_lin * x0) as f32);
            channel_slot.fit = Some(FitMeta {
                fit_type: Some("poly2".to_string()),
                a: Some(a as f32),
                b: Some(b as f32),
                c: Some(0.0),
                d: Some(0.0),
                x0: Some(x0 as f32),
                ..FitMeta::default()
            });
        }
        "poly3" | "cubic" => {
            let (a, b, c, d) = fit_poly3(&xs, &ys)?;
            channel_slot.linear.m = Some(c as f32);
            channel_slot.linear.b = Some(d as f32);
            channel_slot.fit = Some(FitMeta {
                fit_type: Some("poly3".to_string()),
                a: Some(a as f32),
                b: Some(b as f32),
                c: Some(c as f32),
                d: Some(d as f32),
                ..FitMeta::default()
            });
        }
        "poly3_zero" | "cubic_zero" => {
            let x0 = zero_hint.ok_or_else(|| "poly3_zero fit unavailable".to_string())?;
            let xs_shift: Vec<f64> = xs.iter().map(|x| x - x0).collect();
            let (a, b, c) = fit_poly3_through_zero(&xs_shift, &ys)?;
            channel_slot.linear.m = Some(c as f32);
            channel_slot.linear.b = Some((-c * x0) as f32);
            channel_slot.fit = Some(FitMeta {
                fit_type: Some("poly3".to_string()),
                a: Some(a as f32),
                b: Some(b as f32),
                c: Some(c as f32),
                d: Some(0.0),
                x0: Some(x0 as f32),
                ..FitMeta::default()
            });
        }
        "poly4" | "quartic" => {
            let (a, b, c, d, e) = fit_poly4(&xs, &ys)?;
            channel_slot.linear.m = Some(d as f32);
            channel_slot.linear.b = Some(e as f32);
            channel_slot.fit = Some(FitMeta {
                fit_type: Some("poly4".to_string()),
                a: Some(a as f32),
                b: Some(b as f32),
                c: Some(c as f32),
                d: Some(d as f32),
                e: Some(e as f32),
                x0: None,
            });
        }
        "poly4_zero" | "quartic_zero" => {
            let x0 = zero_hint.ok_or_else(|| "poly4_zero fit unavailable".to_string())?;
            let xs_shift: Vec<f64> = xs.iter().map(|x| x - x0).collect();
            let (a, b, c, d) = fit_poly4_through_zero(&xs_shift, &ys)?;
            channel_slot.linear.m = Some(d as f32);
            channel_slot.linear.b = Some((-d * x0) as f32);
            channel_slot.fit = Some(FitMeta {
                fit_type: Some("poly4".to_string()),
                a: Some(a as f32),
                b: Some(b as f32),
                c: Some(c as f32),
                d: Some(d as f32),
                e: Some(0.0),
                x0: Some(x0 as f32),
            });
        }
        _ => return Err("invalid fit mode".to_string()),
    }
    Ok(())
}

pub(super) fn fit_for_channel_key<'a>(
    cfg: &'a CalibrationFile,
    channel: &str,
) -> Option<&'a FitMeta> {
    cfg.channels.get(channel).and_then(|c| c.fit.as_ref())
}

pub(super) fn fit_mode_candidates_from_meta(meta: &FitMeta) -> &'static [&'static str] {
    match meta.fit_type.as_deref().unwrap_or("linear") {
        "poly4" => {
            if meta.x0.is_some() {
                &["poly4_zero", "quartic_zero"]
            } else {
                &["poly4", "quartic"]
            }
        }
        "poly3" => {
            if meta.x0.is_some() {
                &["poly3_zero", "cubic_zero"]
            } else {
                &["poly3", "cubic"]
            }
        }
        "poly2" => {
            if meta.x0.is_some() {
                &["poly2_zero", "parabolic_zero", "quadratic_zero"]
            } else {
                &["poly2", "parabolic", "quadratic"]
            }
        }
        _ => {
            if meta.x0.is_some() {
                &["linear_zero"]
            } else {
                &["linear"]
            }
        }
    }
}

pub(super) fn resolved_fit_mode_for_channel_key(
    cfg: &CalibrationFile,
    channel: &str,
    available_modes: &[String],
) -> Option<String> {
    let fit = fit_for_channel_key(cfg, channel)?;
    fit_mode_candidates_from_meta(fit)
        .iter()
        .find(|candidate| available_modes.iter().any(|mode| mode == **candidate))
        .map(|candidate| (*candidate).to_string())
        .or_else(|| fit.fit_type.clone())
}

pub(super) fn linear_for_channel_key<'a>(
    cfg: &'a CalibrationFile,
    channel: &str,
) -> (&'a ChannelLinear, Option<&'a FitMeta>) {
    static DEFAULT_LINEAR: ChannelLinear = ChannelLinear {
        m: Some(1.0),
        b: Some(0.0),
    };
    cfg.channels
        .get(channel)
        .map(|c| (&c.linear, c.fit.as_ref()))
        .unwrap_or((&DEFAULT_LINEAR, None))
}

pub(super) fn eval_fit_key(cfg: &CalibrationFile, channel: &str, raw: f32) -> Option<f32> {
    let (linear, fit) = linear_for_channel_key(cfg, channel);
    let value = eval_fit_parts(linear, fit, raw)?;
    let zero_raw = cfg
        .channels
        .get(channel)
        .and_then(|channel| channel.zero_raw);
    let zero_offset = zero_raw
        .and_then(|baseline_raw| eval_fit_parts(linear, fit, baseline_raw))
        .unwrap_or(0.0);
    Some(value - zero_offset)
}

pub(super) fn eval_fit_parts(
    linear: &ChannelLinear,
    fit: Option<&FitMeta>,
    raw: f32,
) -> Option<f32> {
    let fit_type = fit.and_then(|f| f.fit_type.as_deref());
    if let Some(meta) = fit {
        let x = raw - meta.x0.unwrap_or(0.0);
        if fit_type == Some("poly4") {
            return Some(
                meta.a? * x.powi(4)
                    + meta.b? * x.powi(3)
                    + meta.c.unwrap_or(0.0) * x * x
                    + meta.d.unwrap_or(0.0) * x
                    + meta.e.unwrap_or(0.0),
            );
        }
        if fit_type == Some("poly3") {
            return Some(
                meta.a? * x * x * x
                    + meta.b? * x * x
                    + meta.c.unwrap_or(0.0) * x
                    + meta.d.unwrap_or(0.0),
            );
        }
        if fit_type == Some("poly2") {
            return Some(meta.a? * x * x + meta.b? * x + meta.c.unwrap_or(0.0));
        }
    }
    Some(linear.m? * raw + linear.b.unwrap_or(0.0))
}

pub(super) fn fit_details_text_key(cfg: &CalibrationFile, channel: &str) -> Option<String> {
    fit_details_text_parts(linear_for_channel_key(cfg, channel))
}

pub(super) fn fit_details_text_parts(
    (linear, fit): (&ChannelLinear, Option<&FitMeta>),
) -> Option<String> {
    let fit_type = fit.and_then(|f| f.fit_type.as_deref()).unwrap_or("linear");

    match fit_type {
        "poly4" => {
            let meta = fit?;
            Some(format!(
                "a={} b={} c={} d={} e={} x0={}",
                fmt_fixed(meta.a, 10, 4),
                fmt_fixed(meta.b, 10, 4),
                fmt_fixed(meta.c, 10, 4),
                fmt_fixed(meta.d, 10, 4),
                fmt_fixed(meta.e, 10, 4),
                fmt_fixed(meta.x0, 10, 4)
            ))
        }
        "poly3" => {
            let meta = fit?;
            Some(format!(
                "a={} b={} c={} d={} x0={}",
                fmt_fixed(meta.a, 10, 4),
                fmt_fixed(meta.b, 10, 4),
                fmt_fixed(meta.c, 10, 4),
                fmt_fixed(meta.d, 10, 4),
                fmt_fixed(meta.x0, 10, 4)
            ))
        }
        "poly2" => {
            let meta = fit?;
            Some(format!(
                "a={} b={} c={} x0={}",
                fmt_fixed(meta.a, 10, 4),
                fmt_fixed(meta.b, 10, 4),
                fmt_fixed(meta.c, 10, 4),
                fmt_fixed(meta.x0, 10, 4)
            ))
        }
        _ => {
            if linear.m.is_none() && linear.b.is_none() && fit.and_then(|f| f.x0).is_none() {
                return None;
            }
            Some(format!(
                "m={} b={} x0={}",
                fmt_fixed(linear.m, 10, 4),
                fmt_fixed(linear.b, 10, 4),
                fmt_fixed(fit.and_then(|f| f.x0), 10, 4)
            ))
        }
    }
}

/// Fit error at a calibration point: fitted kg minus the known kg.
pub(super) fn point_residual_kg(
    cfg: &CalibrationFile,
    channel: &str,
    reading: f32,
    expected: f32,
) -> Option<f32> {
    eval_fit_key(cfg, channel, reading)
        .map(|fitted| fitted - expected)
        .filter(|value| value.is_finite())
}

/// Average sensitivity of the fit over the captured span (kg per stored
/// unit, i.e. kg/V for load cells): the secant between the lowest and highest
/// reading. Exact for linear fits; a summary for polynomial ones.
pub(super) fn fit_span_slope(
    cfg: &CalibrationFile,
    channel: &str,
    readings: &[f32],
) -> Option<f32> {
    let low = readings
        .iter()
        .copied()
        .filter(|v| v.is_finite())
        .min_by(f32::total_cmp)?;
    let high = readings
        .iter()
        .copied()
        .filter(|v| v.is_finite())
        .max_by(f32::total_cmp)?;
    if (high - low).abs() <= f32::EPSILON * high.abs().max(1.0) {
        return None;
    }
    let slope =
        (eval_fit_key(cfg, channel, high)? - eval_fit_key(cfg, channel, low)?) / (high - low);
    slope.is_finite().then_some(slope)
}

/// Load-cell fit summary in physical units: kg = f(V).
pub(super) fn fit_details_text_voltage(
    cfg: &CalibrationFile,
    channel: &str,
    unit: calibration_capture::ReadingUnit,
) -> Option<String> {
    let (linear, fit) = linear_for_channel_key(cfg, channel);
    let fit_type = fit.and_then(|f| f.fit_type.as_deref()).unwrap_or("linear");
    let mut readings: Vec<f32> = channel_points_by_key(cfg, channel)
        .iter()
        .map(|(v, _)| *v)
        .collect();
    readings.extend(zero_raw_for_channel_key(cfg, channel));
    let zero = zero_raw_for_channel_key(cfg, channel)
        .or_else(|| fit.and_then(|f| f.x0))
        .map(|v| format!(", zero {}", unit.format(v, 6)))
        .unwrap_or_default();
    // What is drawn is the re-zeroed curve base(V) - base(zero): name the
    // offset so the text evaluates to the drawn line.
    let offset = rezero_offset(cfg, channel);
    let shown_offset = zero_raw_for_channel_key(cfg, channel).is_some() && offset.abs() >= 0.0005;
    if matches!(fit_type, "poly2" | "poly3" | "poly4") {
        let coefficients = fit_details_text_parts((linear, fit))?;
        let slope = fit_span_slope(cfg, channel, &readings)
            .map(|m| format!("; mean slope {m:.4} kg/V over the points"))
            .unwrap_or_default();
        let rezero = if shown_offset {
            format!("; minus the re-zero offset {offset:.4} kg")
        } else {
            String::new()
        };
        return Some(format!(
            "kg = {fit_type}(V): {coefficients} (x in V){rezero}{slope}{zero}"
        ));
    }
    let m = linear.m?;
    let b = linear.b.unwrap_or(0.0);
    if shown_offset {
        return Some(format!(
            "kg = m·V + b: slope {m:.4} kg/V, intercept {:+.4} kg after the re-zero (fit b {b:+.4} kg, re-zero offset {:+.4} kg){zero}",
            b - offset,
            -offset
        ));
    }
    Some(format!(
        "kg = m·V + b: slope {m:.4} kg/V, intercept {b:+.4} kg{zero}"
    ))
}
