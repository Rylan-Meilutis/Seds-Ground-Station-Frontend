//! The Simulator's runs as the station serves them (GroundStation26
//! docs/simulator-runs.md, `/api/sim/...`): paths, units, the series as chart
//! lines, events, phases, the list's search/sort/filter, and the landing
//! map's geometry (local east/north metres around the pad, the web-mercator
//! tiles that cover it). Nothing here knows the vehicle or the station: the
//! engines, motor models, presets, labels and checks are the station's.
use serde_json::Value;

pub(crate) const CATALOG_PATH: &str = "/api/sim/catalog";
pub(crate) const RUNS_PATH: &str = "/api/sim/runs";
pub(crate) const IMPORT_PATH: &str = "/api/sim/runs/import";
pub(crate) const SETTINGS_PATH: &str = "/api/sim/settings";
pub(crate) const PRESETS_PATH: &str = "/api/sim/presets";
/// What every run says it is (the station's `label`, this when it has none).
pub(crate) const LABEL: &str = "SIMULATION";

pub(crate) fn run_path(id: &str) -> String {
    format!("{RUNS_PATH}/{}", encode(id))
}

pub(crate) fn run_export_path(id: &str, what: &str) -> String {
    format!("{RUNS_PATH}/{}/{what}", encode(id))
}

fn encode(id: &str) -> String {
    id.chars()
        .filter(|c| c.is_ascii_alphanumeric() || matches!(c, '-' | '_' | '.'))
        .collect()
}

pub(crate) fn f(v: &Value) -> Option<f64> {
    v.as_f64().filter(|x| x.is_finite())
}

// ------------------------------------------------------------------ units

/// The viewer's units (the Map's distance-unit setting): metric, or
/// imperial (ft, mph, °F, lb). Pressures stay in psi, the station's unit.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct Units {
    pub metric: bool,
}

impl Units {
    pub(crate) fn of_user() -> Self {
        Self {
            metric: super::super::persist::get_string(
                super::super::dashboard_storage::MAP_DISTANCE_UNITS_STORAGE_KEY,
            )
            .is_some_and(|v| v == "metric"),
        }
    }
    pub(crate) fn alt_unit(self) -> &'static str {
        if self.metric { "m" } else { "ft" }
    }
    /// An altitude or height in the unit (no unit text).
    pub(crate) fn alt(self, m: f64) -> f64 {
        if self.metric { m } else { m / 0.3048 }
    }
    pub(crate) fn alt_text(self, m: f64) -> String {
        format!(
            "{} {}",
            crate::telemetry_dashboard::number_text::grouped(self.alt(m), 0),
            self.alt_unit()
        )
    }
    /// A ground distance: m/km or ft/mi.
    pub(crate) fn dist_text(self, m: f64) -> String {
        super::los_prediction::distance_text(m, self.metric)
    }
    pub(crate) fn speed_unit(self) -> &'static str {
        if self.metric { "m/s" } else { "ft/s" }
    }
    pub(crate) fn speed(self, mps: f64) -> f64 {
        if self.metric { mps } else { mps / 0.3048 }
    }
    pub(crate) fn speed_text(self, mps: f64) -> String {
        format!(
            "{} {}",
            crate::telemetry_dashboard::number_text::grouped(self.speed(mps), 0),
            self.speed_unit()
        )
    }
    /// A wind speed: m/s or mph.
    pub(crate) fn wind_text(self, mps: f64) -> String {
        if self.metric {
            format!("{mps:.1} m/s")
        } else {
            format!("{:.1} mph", mps * 2.236_936)
        }
    }
    pub(crate) fn accel_unit(self) -> &'static str {
        if self.metric { "m/s²" } else { "ft/s²" }
    }
    pub(crate) fn temp_text(self, c: f64) -> String {
        if self.metric {
            format!("{c:.1} °C")
        } else {
            format!("{:.1} °F", c * 9.0 / 5.0 + 32.0)
        }
    }
    pub(crate) fn mass_text(self, kg: f64) -> String {
        if self.metric {
            format!("{kg:.2} kg")
        } else {
            format!("{:.2} lb", kg * 2.204_623)
        }
    }
    pub(crate) fn force_unit(self) -> &'static str {
        if self.metric { "N" } else { "lbf" }
    }
    pub(crate) fn force(self, n: f64) -> f64 {
        if self.metric { n } else { n * 0.224_809 }
    }
    pub(crate) fn force_text(self, n: f64) -> String {
        format!(
            "{} {}",
            crate::telemetry_dashboard::number_text::grouped(self.force(n), 0),
            self.force_unit()
        )
    }
    pub(crate) fn impulse_text(self, ns: f64) -> String {
        if self.metric {
            format!(
                "{} N·s",
                crate::telemetry_dashboard::number_text::grouped(ns, 0)
            )
        } else {
            format!(
                "{} lbf·s",
                crate::telemetry_dashboard::number_text::grouped(ns * 0.224_809, 0)
            )
        }
    }
}

// ------------------------------------------------------------------ series

/// One column of a run's series against its time (`t_s`), finite points only.
pub(crate) fn series(run: &Value, key: &str, scale: impl Fn(f64) -> f64) -> Vec<[f64; 2]> {
    let s = &run["result"]["series"];
    let (Some(t), Some(y)) = (s["t_s"].as_array(), s[key].as_array()) else {
        return Vec::new();
    };
    t.iter()
        .zip(y)
        .filter_map(|(t, y)| Some([f(t)?, scale(f(y)?)]))
        .collect()
}

/// The run's events `(t_s, label, kind)`, time-ordered.
pub(crate) fn events(run: &Value) -> Vec<(f64, String, String)> {
    let mut out: Vec<(f64, String, String)> = run["result"]["events"]
        .as_array()
        .into_iter()
        .flatten()
        .filter_map(|e| {
            Some((
                f(&e["t_s"])?,
                e["label"]
                    .as_str()
                    .or_else(|| e["kind"].as_str())?
                    .to_string(),
                e["kind"].as_str().unwrap_or("").to_string(),
            ))
        })
        .collect();
    out.sort_by(|a, b| a.0.total_cmp(&b.0));
    out
}

/// The run's phases `(start_s, end_s, phase)`.
pub(crate) fn phases(run: &Value) -> Vec<(f64, f64, String)> {
    run["result"]["phases"]
        .as_array()
        .into_iter()
        .flatten()
        .filter_map(|p| {
            Some((
                f(&p["start_s"])?,
                f(&p["end_s"])?,
                p["phase"].as_str()?.to_string(),
            ))
        })
        .collect()
}

/// The Map page's phase colours (static/ground_map MAP_OVERLAY_PHASE_COLORS).
pub(crate) fn phase_color(phase: &str) -> &'static str {
    match phase {
        "pad" => "#94a3b8",
        "boost" => "#f97316",
        "coast" => "#facc15",
        "apogee" => "#ffffff",
        "drogue" => "#38bdf8",
        "main" => "#22c55e",
        "landed" => "#a78bfa",
        _ => "#64748b",
    }
}

/// Colours of the runs in a comparison (the Map page's searcher colours).
pub(crate) const RUN_COLORS: [&str; 6] = [
    "#0ea5e9", "#eab308", "#ec4899", "#14b8a6", "#f97316", "#8b5cf6",
];
/// The Map page's landing area (MAP_OVERLAY_LANDING_*) and LOS colours.
pub(crate) const LANDING_COLOR: &str = "#d8b4fe";
pub(crate) const LANDING_FILL: &str = "#a855f7";
pub(crate) const LANDING_CASING: &str = "#0f172a";
pub(crate) const LOS_COLOR: &str = "#f472b6";

/// The x span of runs: 0 to the latest end of any.
pub(crate) fn time_span(runs: &[Value]) -> f64 {
    runs.iter()
        .filter_map(|r| r["result"]["series"]["t_s"].as_array()?.last().and_then(f))
        .fold(1.0, f64::max)
}

// ------------------------------------------------------------------ list

/// The list's sort orders.
pub(crate) const SORTS: [(&str, &str); 4] = [
    ("newest", "Newest first"),
    ("oldest", "Oldest first"),
    ("apogee", "Highest apogee"),
    ("name", "Name"),
];

/// Deletion uses all saved rows, independent of a temporary search filter.
/// Polling may remove a selected ID or mark it busy before a user opens review.
pub(super) fn picked_available(rows: &[Value], running: Option<&str>, picked: &[String]) -> bool {
    picked.iter().all(|id| {
        running != Some(id.as_str())
            && rows
                .iter()
                .any(|row| row["id"] == id.as_str() && row["status"] != "running")
    })
}

/// Rows that match the search (name, note, inputs, creator), the kind
/// (`all`, `flight`, `ground_test`, `pinned`), in the sort order. Pinned
/// rows first under every order but `oldest`.
pub(crate) fn filter_rows(rows: &[Value], query: &str, kind: &str, sort: &str) -> Vec<Value> {
    let q = query.trim().to_lowercase();
    let mut out: Vec<Value> = rows
        .iter()
        .filter(|r| match kind {
            "flight" | "ground_test" => r["kind"] == kind,
            "pinned" => r["pinned"] == true,
            _ => true,
        })
        .filter(|r| {
            q.is_empty()
                || ["name", "note", "inputs_summary", "created_by", "id"]
                    .iter()
                    .any(|k| {
                        r[*k]
                            .as_str()
                            .is_some_and(|s| s.to_lowercase().contains(&q))
                    })
        })
        .cloned()
        .collect();
    let created = |r: &Value| r["created_ms"].as_i64().unwrap_or(0);
    match sort {
        "oldest" => out.sort_by_key(created),
        "apogee" => out.sort_by(|a, b| {
            f(&b["headline"]["apogee_m"])
                .unwrap_or(f64::MIN)
                .total_cmp(&f(&a["headline"]["apogee_m"]).unwrap_or(f64::MIN))
        }),
        "name" => out.sort_by_key(|r| r["name"].as_str().unwrap_or("").to_lowercase()),
        _ => out.sort_by_key(|r| std::cmp::Reverse(created(r))),
    }
    if sort != "oldest" {
        out.sort_by_key(|r| r["pinned"] != true);
    }
    out
}

/// The list's key figures in one line.
pub(crate) fn headline_text(row: &Value, units: Units) -> String {
    let h = &row["headline"];
    let mut parts = Vec::new();
    if let Some(a) = f(&h["apogee_m"]) {
        parts.push(format!("apogee {}", units.alt_text(a)));
    }
    if let Some(d) = f(&h["drift_m"]) {
        parts.push(format!("drift {}", units.dist_text(d)));
    }
    if let Some(i) = f(&h["impulse_ns"]).filter(|_| row["kind"] == "ground_test") {
        parts.push(units.impulse_text(i));
    }
    if h["fell_back"] == true {
        parts.push("fell back to the predicted curve".into());
    }
    if let (Some(p), Some(t)) = (h["checks_passed"].as_u64(), h["checks_total"].as_u64()) {
        parts.push(format!("{p}/{t} checks"));
    }
    parts.join(" · ")
}

pub(crate) fn kind_label(kind: &str) -> &'static str {
    match kind {
        "ground_test" => "Ground test",
        "flight" => "Flight",
        _ => "Run",
    }
}

/// The model the page runs (`catalog.model`), as one line: the station's
/// reason when it runs its fallback (`true`), else the model's label, version
/// commit included. None when the station does not say.
pub(crate) fn model_line(model: &Value) -> Option<(String, bool)> {
    let text = |k: &str| model[k].as_str().map(str::trim).filter(|s| !s.is_empty());
    if let Some(reason) = text("reason") {
        return Some((reason.to_owned(), true));
    }
    let label = text("label")?;
    Some((
        match text("program_commit") {
            Some(c) => format!("Motor model: {label} · commit {c}"),
            None => format!("Motor model: {label}"),
        },
        false,
    ))
}

/// What made a run's motor (`motor_provider`), as one line: the provider's
/// label, motor file, grain and commit, or the model it chose.
pub(crate) fn made_by(made: &Value) -> Option<String> {
    let text = |v: &Value| {
        v.as_str()
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .map(str::to_owned)
    };
    let mut parts = vec![text(&made["label"])?];
    parts.extend(text(&made["motor_file"]["name"]));
    parts.extend(text(&made["grain"]));
    if made["motor_file"].is_null() {
        parts.extend(text(&made["model"]));
    }
    parts.extend(text(&made["program_commit"]).map(|c| format!("commit {c}")));
    Some(format!("Motor: {}", parts.join(" · ")))
}

/// Bytes as KB/MB.
pub(crate) fn bytes_text(b: u64) -> String {
    if b >= 1 << 20 {
        format!("{:.1} MB", b as f64 / (1 << 20) as f64)
    } else {
        format!("{:.0} KB", (b as f64 / 1024.0).ceil())
    }
}

// ------------------------------------------------------------------ geometry

const M_PER_DEG: f64 = 111_320.0;
const EARTH_CIRCUMFERENCE_M: f64 = 40_075_016.686;

/// East/north metres of a point from the pad (equirectangular; the area is
/// a few km).
pub(crate) fn en_of(pad: (f64, f64), lat: f64, lon: f64) -> (f64, f64) {
    (
        (lon - pad.1) * M_PER_DEG * pad.0.to_radians().cos(),
        (lat - pad.0) * M_PER_DEG,
    )
}

pub(crate) fn lat_lon_of(pad: (f64, f64), e: f64, n: f64) -> (f64, f64) {
    (
        pad.0 + n / M_PER_DEG,
        pad.1 + e / (M_PER_DEG * pad.0.to_radians().cos()),
    )
}

/// A run's pad (the site's latitude and longitude).
pub(crate) fn pad_of(run: &Value) -> Option<(f64, f64)> {
    let s = &run["result"]["site"];
    Some((f(&s["lat_deg"])?, f(&s["lon_deg"])?))
}

/// The ground track `(east, north)`.
pub(crate) fn track_en(run: &Value) -> Vec<(f64, f64)> {
    run["result"]["trajectory"]
        .as_array()
        .into_iter()
        .flatten()
        .filter_map(|p| Some((f(&p[1])?, f(&p[2])?)))
        .collect()
}

/// The drift from the pad: distance and bearing (clockwise from north) of
/// the landing, from the run's own figures.
pub(crate) fn drift(run: &Value) -> Option<(f64, f64)> {
    let l = &run["result"]["stats"]["landing"];
    Some((f(&l["drift_m"])?, f(&l["drift_bearing_deg"])?))
}

/// "1.02 km at 120° (ESE) from the pad".
pub(crate) fn drift_text(run: &Value, units: Units) -> Option<String> {
    let (d, b) = drift(run)?;
    Some(format!(
        "{} at {b:.0}° ({}) from the pad",
        units.dist_text(d),
        super::los_prediction::cardinal(b)
    ))
}

/// The bounds `(min_e, min_n, max_e, max_n)` the map shows: the pad, the
/// landing circle, the tracks, the landing ellipses and the LOS landing,
/// squared and with a margin.
pub(crate) fn map_bounds(runs: &[Value], circle_m: Option<f64>) -> (f64, f64, f64, f64) {
    let mut pts: Vec<(f64, f64)> = vec![(0.0, 0.0)];
    if let Some(r) = circle_m {
        pts.extend([(-r, -r), (r, r)]);
    }
    for run in runs {
        pts.extend(track_en(run));
        let z = &run["result"]["landing_zone"];
        if let (Some(e), Some(n), Some(a)) = (
            f(&z["center_e_m"]),
            f(&z["center_n_m"]),
            f(&z["semi_major_m"]),
        ) {
            pts.extend([(e - a, n - a), (e + a, n + a)]);
        }
        let los = &run["result"]["link"]["los"]["landing"];
        if let (Some(e), Some(n)) = (f(&los["e_m"]), f(&los["n_m"])) {
            pts.push((e, n));
        }
    }
    let (mut x0, mut y0, mut x1, mut y1) = (f64::MAX, f64::MAX, f64::MIN, f64::MIN);
    for (e, n) in pts {
        x0 = x0.min(e);
        y0 = y0.min(n);
        x1 = x1.max(e);
        y1 = y1.max(n);
    }
    let side = (x1 - x0).max(y1 - y0).max(200.0) * 1.12;
    let (cx, cy) = ((x0 + x1) / 2.0, (y0 + y1) / 2.0);
    (
        cx - side / 2.0,
        cy - side / 2.0,
        cx + side / 2.0,
        cy + side / 2.0,
    )
}

/// The web-mercator zoom whose tiles show `width_m` in about three tiles.
pub(crate) fn tile_zoom(lat: f64, width_m: f64) -> u32 {
    let per_tile = width_m / 3.0;
    let z = (EARTH_CIRCUMFERENCE_M * lat.to_radians().cos() / per_tile.max(1.0)).log2();
    (z.floor() as i64).clamp(3, 19) as u32
}

/// Fractional tile coordinates of a point.
pub(crate) fn tile_xy(lat: f64, lon: f64, z: u32) -> (f64, f64) {
    let n = 2f64.powi(z as i32);
    let x = (lon + 180.0) / 360.0 * n;
    let lat_r = lat.clamp(-85.05, 85.05).to_radians();
    let y = (1.0 - (lat_r.tan() + 1.0 / lat_r.cos()).ln() / std::f64::consts::PI) / 2.0 * n;
    (x, y)
}

/// The latitude and longitude of a tile corner.
pub(crate) fn tile_corner(x: f64, y: f64, z: u32) -> (f64, f64) {
    let n = 2f64.powi(z as i32);
    let lon = x / n * 360.0 - 180.0;
    let lat = (std::f64::consts::PI * (1.0 - 2.0 * y / n))
        .sinh()
        .atan()
        .to_degrees();
    (lat, lon)
}

/// One tile of the picture: z/x/y and its east/north rectangle
/// `(west, south, east, north)` from the pad.
#[derive(Clone, Debug, PartialEq)]
pub(crate) struct Tile {
    pub z: u32,
    pub x: u32,
    pub y: u32,
    pub rect: (f64, f64, f64, f64),
}

/// The tiles covering the bounds around the pad (at most 36).
pub(crate) fn tiles_for(pad: (f64, f64), bounds: (f64, f64, f64, f64)) -> Vec<Tile> {
    let z = tile_zoom(pad.0, bounds.2 - bounds.0);
    let (lat_sw, lon_sw) = lat_lon_of(pad, bounds.0, bounds.1);
    let (lat_ne, lon_ne) = lat_lon_of(pad, bounds.2, bounds.3);
    let (x0, y1) = tile_xy(lat_sw, lon_sw, z);
    let (x1, y0) = tile_xy(lat_ne, lon_ne, z);
    let max = 2u32.pow(z) - 1;
    let mut out = Vec::new();
    for ty in (y0.floor() as u32)..=(y1.floor() as u32).min(max) {
        for tx in (x0.floor() as u32)..=(x1.floor() as u32).min(max) {
            let (n_lat, w_lon) = tile_corner(f64::from(tx), f64::from(ty), z);
            let (s_lat, e_lon) = tile_corner(f64::from(tx + 1), f64::from(ty + 1), z);
            let (w, s) = en_of(pad, s_lat, w_lon);
            let (e, n) = en_of(pad, n_lat, e_lon);
            out.push(Tile {
                z,
                x: tx,
                y: ty,
                rect: (w, s, e, n),
            });
            if out.len() >= 36 {
                return out;
            }
        }
    }
    out
}

/// A round grid step (m) giving 3-6 cells across `width_m`, and its label in
/// the viewer's units.
pub(crate) fn grid_step(width_m: f64, units: Units) -> (f64, String) {
    let steps_m: &[(f64, &str)] = &[
        (10.0, "10 m"),
        (20.0, "20 m"),
        (50.0, "50 m"),
        (100.0, "100 m"),
        (200.0, "200 m"),
        (500.0, "500 m"),
        (1000.0, "1 km"),
        (2000.0, "2 km"),
        (5000.0, "5 km"),
        (10000.0, "10 km"),
        (20000.0, "20 km"),
    ];
    let steps_ft: &[(f64, &str)] = &[
        (50.0 * 0.3048, "50 ft"),
        (100.0 * 0.3048, "100 ft"),
        (200.0 * 0.3048, "200 ft"),
        (500.0 * 0.3048, "500 ft"),
        (1000.0 * 0.3048, "1000 ft"),
        (804.672, "0.5 mi"),
        (1609.344, "1 mi"),
        (3218.688, "2 mi"),
        (8046.72, "5 mi"),
        (16093.44, "10 mi"),
    ];
    let steps = if units.metric { steps_m } else { steps_ft };
    let mut sorted: Vec<(f64, &str)> = steps.to_vec();
    sorted.sort_by(|a, b| a.0.total_cmp(&b.0));
    for (m, label) in &sorted {
        if width_m / m <= 6.0 {
            return (*m, (*label).to_string());
        }
    }
    let last = sorted[sorted.len() - 1];
    (last.0, last.1.to_string())
}

/// The side profile: `(downrange along the drift, height)` of a run's
/// trajectory. Downrange is the projection on the landing's bearing.
pub(crate) fn profile(run: &Value, bearing_deg: f64) -> Vec<[f64; 2]> {
    let (s, c) = (
        bearing_deg.to_radians().sin(),
        bearing_deg.to_radians().cos(),
    );
    run["result"]["trajectory"]
        .as_array()
        .into_iter()
        .flatten()
        .filter_map(|p| Some([f(&p[1])? * s + f(&p[2])? * c, f(&p[3])?]))
        .collect()
}

/// A trajectory `[t, east, north, up]` (the station's nominal one, from the
/// apogee planner) as profile points along the bearing.
pub(crate) fn profile_of_trajectory(points: &Value, bearing_deg: f64) -> Vec<[f64; 2]> {
    profile(
        &serde_json::json!({"result": {"trajectory": points}}),
        bearing_deg,
    )
}

/// Each event of a run on the profile: `(downrange, height, label, kind)`.
pub(crate) fn profile_events(run: &Value, bearing_deg: f64) -> Vec<(f64, f64, String, String)> {
    let (s, c) = (
        bearing_deg.to_radians().sin(),
        bearing_deg.to_radians().cos(),
    );
    run["result"]["events"]
        .as_array()
        .into_iter()
        .flatten()
        .filter_map(|e| {
            Some((
                f(&e["e_m"])? * s + f(&e["n_m"])? * c,
                f(&e["u_m"])?,
                e["label"].as_str()?.to_string(),
                e["kind"].as_str()?.to_string(),
            ))
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn the_model_and_what_made_a_run_are_the_stations_words() {
        let sample = json!({"provider": "sample", "label": "Sample model 1.0", "program_commit": "abc1234", "reason": null});
        assert_eq!(
            model_line(&sample),
            Some((
                "Motor model: Sample model 1.0 · commit abc1234".into(),
                false
            ))
        );
        let fallback = json!({"provider": "built-in", "label": "Built-in", "reason": "The sample model is absent here."});
        assert_eq!(
            model_line(&fallback),
            Some(("The sample model is absent here.".into(), true))
        );
        assert_eq!(model_line(&Value::Null), None);
        let made = json!({"label": "Sample model 1.0", "motor_file": {"name": "M"}, "grain": "g", "program_commit": "abc1234"});
        assert_eq!(
            made_by(&made).as_deref(),
            Some("Motor: Sample model 1.0 · M · g · commit abc1234")
        );
        let built = json!({"label": "Built-in", "model": "curve", "reason": "x"});
        assert_eq!(made_by(&built).as_deref(), Some("Motor: Built-in · curve"));
        assert_eq!(made_by(&Value::Null), None);
    }

    fn fixture(name: &str) -> Value {
        crate::backend_contract::fixture(name)
    }

    #[test]
    fn the_series_and_events_are_the_stations() {
        let run = fixture("sim/run-flight");
        let alt = series(&run, "altitude_m", |m| m);
        assert_eq!(
            alt.len(),
            run["result"]["series"]["t_s"].as_array().unwrap().len()
        );
        let top = alt.iter().map(|p| p[1]).fold(f64::MIN, f64::max);
        let apogee = f(&run["result"]["stats"]["apogee_m"]).unwrap();
        assert!((top - apogee).abs() < 2.0, "{top} {apogee}");
        let ev = events(&run);
        assert!(ev.windows(2).all(|w| w[0].0 <= w[1].0));
        for label in ["Apogee", "Drogue", "Main", "Landing", "Radio cut"] {
            assert!(ev.iter().any(|e| e.1 == label), "{label}: {ev:?}");
        }
        assert!(phases(&run).iter().any(|p| p.2 == "drogue"));
        // Units: feet are the metres over 0.3048.
        let ft = series(&run, "altitude_m", |m| Units { metric: false }.alt(m));
        assert!((ft[ft.len() / 2][1] * 0.3048 - alt[alt.len() / 2][1]).abs() < 1e-6);
    }

    #[test]
    fn the_drift_and_its_bearing_match_the_landing_point() {
        let run = fixture("sim/run-flight");
        let (d, b) = drift(&run).unwrap();
        let land = &run["result"]["stats"]["landing"];
        let (e, n) = (f(&land["e_m"]).unwrap(), f(&land["n_m"]).unwrap());
        assert!(((e * e + n * n).sqrt() - d).abs() < 1.0);
        assert!((e.atan2(n).to_degrees().rem_euclid(360.0) - b).abs() < 0.5);
        let text = drift_text(&run, Units { metric: true }).unwrap();
        assert!(text.ends_with("from the pad"), "{text}");
        // The landing's latitude/longitude is the same point.
        let pad = pad_of(&run).unwrap();
        let (le, ln) = en_of(
            pad,
            f(&land["lat_deg"]).unwrap(),
            f(&land["lon_deg"]).unwrap(),
        );
        assert!(
            (le - e).abs() < 3.0 && (ln - n).abs() < 3.0,
            "{le} {ln} vs {e} {n}"
        );
        // The profile ends at the drift distance downrange.
        let prof = profile(&run, b);
        assert!((prof.last().unwrap()[0] - d).abs() < 5.0);
    }

    #[test]
    fn the_map_covers_the_pad_circle_and_landing_with_a_few_tiles() {
        let run = fixture("sim/run-flight");
        let pad = pad_of(&run).unwrap();
        let b = map_bounds(std::slice::from_ref(&run), Some(2000.0));
        assert!(b.0 <= -2000.0 && b.2 >= 2000.0 && b.1 <= -2000.0 && b.3 >= 2000.0);
        let tiles = tiles_for(pad, b);
        assert!((4..=16).contains(&tiles.len()), "{}", tiles.len());
        // The tiles cover the bounds.
        let w = tiles.iter().map(|t| t.rect.0).fold(f64::MAX, f64::min);
        let e = tiles.iter().map(|t| t.rect.2).fold(f64::MIN, f64::max);
        assert!(w <= b.0 && e >= b.2);
        // A tile corner round-trips.
        let (lat, lon) = tile_corner(100.0, 200.0, 10);
        let (x, y) = tile_xy(lat, lon, 10);
        assert!((x - 100.0).abs() < 1e-6 && (y - 200.0).abs() < 1e-6);
        let (step, label) = grid_step(b.2 - b.0, Units { metric: true });
        assert!((b.2 - b.0) / step <= 6.0, "{label}");
        let (_, ft) = grid_step(4500.0, Units { metric: false });
        assert!(ft.ends_with("mi") || ft.ends_with("ft"));
    }

    #[test]
    fn the_other_fixtures_decode_with_their_labels() {
        // A real-hardware station: Run off with the reason.
        let refused = fixture("sim/catalog-refused");
        assert_eq!(refused["run"]["allowed"], false);
        assert!(
            refused["run"]["reason"]
                .as_str()
                .unwrap()
                .contains("real hardware")
        );
        // A ground test: the burn's series and the thrust stream.
        let gt = fixture("sim/run-ground-test");
        assert!(series(&gt, "thrust_n", |n| n).len() > 20);
        assert!(gt["result"]["link"]["batches"].as_u64().unwrap() > 0);
        assert!(headline_text(&gt, Units { metric: true }).contains("checks"));
        // The list: every row labelled SIMULATION.
        let runs = fixture("sim/runs");
        assert_eq!(runs["label"], LABEL);
        assert!(
            runs["runs"]
                .as_array()
                .unwrap()
                .iter()
                .all(|r| r["simulated"] == true)
        );
        // The station's labelled events decode into the replay's track.
        let track: crate::telemetry_dashboard::map_3d::FlightTrack =
            serde_json::from_value(fixture("flight-phases/live-events")).unwrap();
        let labels: Vec<&str> = track
            .events
            .iter()
            .filter_map(|e| e.label.as_deref())
            .collect();
        for l in [
            "Igniter fire sent",
            "Igniter: no current",
            "Igniter current seen",
            "Thrust fallback: predicted curve",
            "Abort",
        ] {
            assert!(labels.contains(&l), "{l}: {labels:?}");
        }
    }

    #[test]
    fn disappearance_or_a_busy_row_retires_the_bulk_deletion_choice() {
        let rows = [
            json!({"id":"a","status":"done"}),
            json!({"id":"b","status":"done"}),
        ];
        let both = vec!["a".to_string(), "b".to_string()];
        assert!(picked_available(&rows, None, &both));
        assert!(!picked_available(&rows[..1], None, &both));
        assert!(!picked_available(&rows, Some("a"), &both));
        let mut updated = rows;
        updated[1]["status"] = json!("running");
        assert!(!picked_available(&updated, None, &both));
        assert!(picked_available(&updated, None, &both[..1]));
    }

    #[test]
    fn the_list_searches_filters_and_sorts_with_pins_first() {
        let rows = vec![
            json!({"id": "a", "name": "Windy", "kind": "flight", "created_ms": 1, "headline": {"apogee_m": 3000.0}}),
            json!({"id": "b", "name": "Ground", "kind": "ground_test", "created_ms": 2, "pinned": true}),
            json!({"id": "c", "name": "calm", "kind": "flight", "created_ms": 3, "note": "windy later", "headline": {"apogee_m": 3100.0}}),
        ];
        let ids = |v: Vec<Value>| {
            v.iter()
                .map(|r| r["id"].as_str().unwrap().to_string())
                .collect::<Vec<_>>()
        };
        assert_eq!(
            ids(filter_rows(&rows, "", "all", "newest")),
            vec!["b", "c", "a"]
        );
        assert_eq!(
            ids(filter_rows(&rows, "", "all", "oldest")),
            vec!["a", "b", "c"]
        );
        assert_eq!(
            ids(filter_rows(&rows, "windy", "all", "newest")),
            vec!["c", "a"]
        );
        assert_eq!(
            ids(filter_rows(&rows, "", "flight", "apogee")),
            vec!["c", "a"]
        );
        assert_eq!(ids(filter_rows(&rows, "", "pinned", "newest")), vec!["b"]);
        assert_eq!(
            ids(filter_rows(&rows, "", "all", "name")),
            vec!["b", "c", "a"]
        );
        assert_eq!(bytes_text(412_345), "403 KB");
        assert_eq!(run_path("sim-1-0a1b2c3d"), "/api/sim/runs/sim-1-0a1b2c3d");
        assert_eq!(run_path("../x"), "/api/sim/runs/..x");
    }
}
