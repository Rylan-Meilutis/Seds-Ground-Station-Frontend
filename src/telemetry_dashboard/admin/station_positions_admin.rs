//! Shared administrator-saved locations: the two stations, the pad (the
//! proximity lock's geofence centre), the FC launch site (primary station
//! only; see `launch_site`) and a manual rocket position with the
//! station's rocket mode (when the station serves it instead of GPS). Two
//! explicit ways to fill a row: the live GPS the station reports for it (the
//! same `/api/antenna/status` fix the map shows) or the location of the device
//! running this page. Either only fills the draft. Nothing is stored until
//! Save.
use super::gps::LocationFailure;
use super::http_get_json;
use super::launch_site::{self, Site};
use super::station_fix::{STATUS_PATH, StationFix, format_age as fix_age};
use dioxus::prelude::*;
use serde::{Deserialize, Serialize};

/// Upper bound on one device-location request, including any permission prompt.
/// The browser's own timeouts (15 s precise, then 10 s coarse) do not count
/// time spent waiting on the prompt.
const LOCATION_DEADLINE_MS: u64 = 45_000;
/// Matches the map's station marker refresh.
const STATION_POLL_MS: u64 = 3_000;
/// The dashboard's own location listener counts as this device's location
/// while its latest reading is at most this old.
#[cfg(target_os = "android")]
const RECENT_DEVICE_FIX_MS: u64 = 120_000;
#[cfg(not(any(target_arch = "wasm32", target_os = "android")))]
const NATIVE_LOCATION_TIMEOUT: std::time::Duration = std::time::Duration::from_secs(20);
/// The saved rows, in the order the station document lists them.
const STATIONS: [&str; ROWS] = ["GroundStation", "RRLS", "Pad", "Rocket"];
const ROWS: usize = 4;
const PAD: usize = 2;
const ROCKET: usize = 3;
/// `locating` while this device's location is requested for the launch site.
const SITE_ROW: usize = ROWS;
/// The station's rocket modes (`rocket_mode`), with what each serves.
const ROCKET_MODES: [(&str, &str); 3] = [
    (
        "auto",
        "Auto: live GPS when it has a fix, else the manual position",
    ),
    ("manual", "Manual position only"),
    ("gps", "Live GPS only"),
];

/// The live positions `/api/antenna/status` reports for the rows that have
/// one: the stations and the rocket (the pad is only ever saved).
#[derive(Clone, Debug, Default, Deserialize, PartialEq)]
struct StationSnapshot {
    #[serde(default)]
    ground_station: Option<StationFix>,
    #[serde(default)]
    rrls: Option<StationFix>,
    #[serde(default)]
    rocket: Option<StationFix>,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
struct Coordinate {
    latitude: f64,
    longitude: f64,
    altitude_m: Option<f64>,
    accuracy_m: Option<f64>,
    source: String,
}
fn default_rocket_mode() -> String {
    "auto".into()
}
#[derive(Clone, Default, Deserialize)]
struct Document {
    revision: u64,
    ground_station: Option<Coordinate>,
    rrls: Option<Coordinate>,
    #[serde(default)]
    pad: Option<Coordinate>,
    #[serde(default)]
    rocket: Option<Coordinate>,
    #[serde(default = "default_rocket_mode")]
    rocket_mode: String,
    #[serde(default)]
    updated_at_ms: Option<i64>,
    #[serde(default)]
    updated_by: Option<String>,
    /// The configured FC launch site (None: the FC's compiled default).
    #[serde(default)]
    launch_site: Option<Site>,
    /// This station takes a launch site (the primary, not the RRLS).
    #[serde(default)]
    launch_site_supported: bool,
}
impl Document {
    fn rows(&self) -> [Option<Coordinate>; ROWS] {
        [
            self.ground_station.clone(),
            self.rrls.clone(),
            self.pad.clone(),
            self.rocket.clone(),
        ]
    }
}
/// The whole document: every row is sent, so an omitted row would clear.
/// The launch site is sent only when it changes (`Some(None)`: reset).
#[derive(Clone, Serialize)]
struct Update {
    expected_revision: u64,
    ground_station: Option<Coordinate>,
    rrls: Option<Coordinate>,
    pad: Option<Coordinate>,
    rocket: Option<Coordinate>,
    rocket_mode: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    launch_site: Option<Option<Site>>,
}
impl Update {
    fn from_rows(
        expected_revision: u64,
        rows: [Option<Coordinate>; ROWS],
        rocket_mode: String,
    ) -> Self {
        let [ground_station, rrls, pad, rocket] = rows;
        Self {
            expected_revision,
            ground_station,
            rrls,
            pad,
            rocket,
            rocket_mode,
            launch_site: None,
        }
    }
}
#[derive(Default, Deserialize)]
struct LocationResult {
    coordinate: Option<Coordinate>,
    /// How old the reading was when it was returned, where known.
    #[serde(default)]
    age_ms: Option<u64>,
    /// Browser/WebView failures arrive as a code; the wording lives here.
    #[serde(default)]
    failure: Option<LocationFailure>,
    /// Native location services report their own wording.
    #[serde(default)]
    error: Option<String>,
}
impl LocationResult {
    fn failed(message: impl Into<String>) -> Self {
        Self {
            error: Some(message.into()),
            ..Self::default()
        }
    }
    #[cfg_attr(
        not(any(target_arch = "wasm32", target_os = "android", test)),
        allow(dead_code)
    )]
    fn failure(failure: LocationFailure) -> Self {
        Self {
            failure: Some(failure),
            ..Self::default()
        }
    }
    fn error_message(&self) -> String {
        self.error
            .clone()
            .or_else(|| self.failure.map(|f| f.message().to_string()))
            .unwrap_or_else(|| "This device did not provide valid coordinates.".into())
    }
}
#[cfg(not(target_arch = "wasm32"))]
impl From<super::gps::DeviceFix> for Coordinate {
    fn from(fix: super::gps::DeviceFix) -> Self {
        Self {
            latitude: fix.latitude,
            longitude: fix.longitude,
            altitude_m: fix.altitude_m,
            accuracy_m: fix.accuracy_m,
            source: "device_location".into(),
        }
    }
}
#[derive(Clone, Default, PartialEq)]
struct Form {
    latitude: String,
    longitude: String,
    altitude: String,
    accuracy: Option<f64>,
    source: String,
    /// Edited since the last load or save.
    dirty: bool,
}

/// Accepts `43.5`, `43,5` (decimal comma), a trailing degree sign and a
/// typographic minus. Grouping separators are rejected rather than guessed.
fn parse_decimal(text: &str) -> Option<f64> {
    let text = text
        .trim()
        .trim_end_matches('°')
        .trim()
        .replace('\u{2212}', "-");
    if text.is_empty()
        || !text
            .chars()
            .all(|c| c.is_ascii_digit() || matches!(c, '.' | ',' | '-' | '+'))
    {
        return None;
    }
    let text = if !text.contains('.') && text.matches(',').count() == 1 {
        text.replace(',', ".")
    } else {
        text
    };
    text.parse::<f64>().ok().filter(|v| v.is_finite())
}

impl Form {
    fn from_coordinate(p: Option<Coordinate>) -> Self {
        match p {
            Some(p) => Self {
                latitude: p.latitude.to_string(),
                longitude: p.longitude.to_string(),
                altitude: p.altitude_m.map(|a| a.to_string()).unwrap_or_default(),
                accuracy: p.accuracy_m,
                source: p.source,
                dirty: false,
            },
            None => Self::default(),
        }
    }
    fn is_empty(&self) -> bool {
        self.latitude.trim().is_empty()
            && self.longitude.trim().is_empty()
            && self.altitude.trim().is_empty()
    }
    /// Any typed edit makes the row a manual entry; a device accuracy no longer applies.
    fn edited(&mut self) {
        self.source = "manual".into();
        self.accuracy = None;
        self.dirty = true;
    }
    fn coordinate(&self, station: &str) -> Result<Option<Coordinate>, String> {
        if self.is_empty() {
            return Ok(None);
        }
        if self.latitude.trim().is_empty() || self.longitude.trim().is_empty() {
            return Err(format!(
                "{station}: enter both latitude and longitude, or Clear the position."
            ));
        }
        let latitude = parse_decimal(&self.latitude)
            .ok_or_else(|| format!("{station}: latitude is not a number."))?;
        let longitude = parse_decimal(&self.longitude)
            .ok_or_else(|| format!("{station}: longitude is not a number."))?;
        if !(-90.0..=90.0).contains(&latitude) || !(-180.0..=180.0).contains(&longitude) {
            return Err(format!(
                "{station}: latitude must be within ±90° and longitude within ±180°."
            ));
        }
        if !crate::geo_position::valid_lat_lon(latitude, longitude) {
            return Err(format!(
                "{station}: 0, 0 is what a receiver without a fix reports; enter the real position or Clear it."
            ));
        }
        let altitude_m = if self.altitude.trim().is_empty() {
            None
        } else {
            Some(
                parse_decimal(&self.altitude)
                    .filter(|v| (-15_000.0..=100_000.0).contains(v))
                    .ok_or_else(|| {
                        format!("{station}: altitude must be a number of metres or left blank.")
                    })?,
            )
        };
        let measured = matches!(self.source.as_str(), "device_location" | "station_gps");
        Ok(Some(Coordinate {
            latitude,
            longitude,
            altitude_m,
            accuracy_m: if measured {
                self.accuracy.filter(|v| v.is_finite() && *v >= 0.0)
            } else {
                None
            },
            source: if measured {
                self.source.as_str()
            } else {
                "manual"
            }
            .into(),
        }))
    }
    fn describe(&self) -> String {
        let measured = |what: &str| match self.accuracy {
            Some(a) => format!("From {what}, ±{}", format_accuracy(a)),
            None => format!("From {what}, accuracy not reported"),
        };
        let mut text = if self.is_empty() {
            "Not set".to_string()
        } else if self.source == "device_location" {
            measured("device location")
        } else if self.source == "station_gps" {
            measured("station GPS")
        } else {
            "Entered manually".into()
        };
        if self.dirty {
            text.push_str(" · not saved yet");
        }
        text
    }
}
fn format_accuracy(meters: f64) -> String {
    if meters >= 1000.0 {
        format!("{:.1} km", meters / 1000.0)
    } else {
        format!("{meters:.0} m")
    }
}
fn format_age(age_ms: i64) -> String {
    let seconds = age_ms.max(0) / 1000;
    match seconds {
        0..=59 => "just now".into(),
        60..=3599 => format!("{} min ago", seconds / 60),
        3600..=86_399 => format!("{} h ago", seconds / 3600),
        _ => format!("{} d ago", seconds / 86_400),
    }
}
fn wall_now_ms() -> i64 {
    #[cfg(target_arch = "wasm32")]
    {
        js_sys::Date::now() as i64
    }
    #[cfg(not(target_arch = "wasm32"))]
    {
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map(|d| d.as_millis() as i64)
            .unwrap_or(0)
    }
}
async fn sleep_ms(ms: u64) {
    #[cfg(target_arch = "wasm32")]
    gloo_timers::future::TimeoutFuture::new(ms as u32).await;
    #[cfg(not(target_arch = "wasm32"))]
    tokio::time::sleep(std::time::Duration::from_millis(ms)).await;
}

/// Web and Android use the WebView's geolocation (secure context and a
/// permission prompt exist there); the script first reuses a recent fix from
/// the dashboard's own location watch. Android first reuses the app's native
/// location listener (the one feeding the map), since the WebView has its own,
/// separate provider that may not have a fix yet. Desktop WebViews and iOS do
/// not grant page geolocation, so those builds ask the operating system once.
async fn device_location() -> LocationResult {
    #[cfg(target_os = "android")]
    if let Some(fix) = super::gps_android::recent_fix(RECENT_DEVICE_FIX_MS) {
        return LocationResult {
            coordinate: Some(fix.into()),
            ..LocationResult::default()
        };
    }
    #[cfg(any(target_arch = "wasm32", target_os = "android"))]
    {
        document::eval(include_str!("../../../assets/browser/station_location.js"))
            .recv::<LocationResult>()
            .await
            .unwrap_or_else(|_| LocationResult::failure(LocationFailure::Unavailable))
    }
    #[cfg(not(any(target_arch = "wasm32", target_os = "android")))]
    {
        match super::gps::one_shot_location(NATIVE_LOCATION_TIMEOUT).await {
            Ok(fix) => LocationResult {
                coordinate: Some(fix.into()),
                ..LocationResult::default()
            },
            Err(message) => LocationResult::failed(message),
        }
    }
}
async fn device_location_bounded() -> LocationResult {
    use futures_util::future::{Either, select};
    let request = std::pin::pin!(device_location());
    let deadline = std::pin::pin!(sleep_ms(LOCATION_DEADLINE_MS));
    match select(request, deadline).await {
        Either::Left((result, _)) => result,
        Either::Right(_) => LocationResult::failed(
            "No location arrived from this device in time. Answer the location prompt, use “Use live station GPS”, or enter coordinates.",
        ),
    }
}
fn valid_position(latitude: f64, longitude: f64) -> bool {
    crate::geo_position::valid_lat_lon(latitude, longitude)
}
/// Read one device fix for this foreground map. This does not edit a form or station settings.
pub(crate) async fn foreground_map_location() -> Result<((f64, f64), u64), String> {
    let result = device_location_bounded().await;
    let reason = if result.failure == Some(LocationFailure::Denied)
        || result.error.as_deref() == Some(LocationFailure::Denied.message())
    {
        if cfg!(target_os = "macos") {
            "Location access denied. Allow this app in System Settings → Privacy & Security → Location Services.".into()
        } else {
            "Location access denied. Allow location for this page or app in device settings.".into()
        }
    } else {
        result.error_message()
    };
    let point = result
        .coordinate
        .filter(|c| valid_position(c.latitude, c.longitude))
        .ok_or(reason)?;
    Ok((
        (point.latitude, point.longitude),
        result.age_ms.unwrap_or_default(),
    ))
}

/// Fills the draft from a measured position, marking it unsaved.
fn fill_measured(form: &mut Form, coordinate: Coordinate, source: &str) {
    let mut next = Form::from_coordinate(Some(Coordinate {
        altitude_m: coordinate.altitude_m.filter(|v| v.is_finite()),
        accuracy_m: coordinate.accuracy_m.filter(|v| v.is_finite() && *v >= 0.0),
        source: source.into(),
        ..coordinate
    }));
    next.dirty = true;
    *form = next;
}
/// Applies this device's fix to the draft. Invalid coordinates never reach the
/// form. Returns the fix age (if reported) for the confirmation message.
fn apply_location(form: &mut Form, result: LocationResult) -> Result<Option<u64>, String> {
    let message = result.error_message();
    let coordinate = result
        .coordinate
        .filter(|c| valid_position(c.latitude, c.longitude))
        .ok_or(message)?;
    fill_measured(form, coordinate, "device_location");
    Ok(result.age_ms)
}

/// The station's fresh GPS fix as the map shows it, or why there is none.
/// Saved fallbacks and stale fixes are never offered as live GPS.
fn live_station_fix(fix: Option<&StationFix>, station: &str) -> Result<StationFix, String> {
    match fix {
        None => Err(format!("{station} is not reporting a GPS position.")),
        Some(f) if f.manual => Err(format!(
            "{station} has no fresh GPS fix; the map is showing its saved position."
        )),
        Some(f) if f.stale => Err(format!(
            "{station}'s last GPS fix is {} old (stale).",
            fix_age(f.age_ms)
        )),
        Some(f) if !f.usable() => Err(format!("{station} reported an invalid GPS position.")),
        Some(f) => Ok(f.clone()),
    }
}
/// Age and quality of a live station fix, e.g. "±3 m · 3-D, sea-level altitude · 2 s old".
fn station_fix_summary(fix: &StationFix) -> String {
    let accuracy = fix
        .accuracy_m
        .filter(|v| v.is_finite() && *v >= 0.0)
        .map(format_accuracy)
        .map(|a| format!("±{a}"))
        .unwrap_or_else(|| "accuracy not reported".into());
    let dimension = match (
        fix.altitude_m.filter(|v| v.is_finite()),
        fix.altitude_reference.as_deref(),
    ) {
        (None, _) => "2-D, no altitude".to_string(),
        (Some(_), Some("mean_sea_level")) => "3-D, sea-level altitude".into(),
        (Some(_), Some("ellipsoid")) => "3-D, ellipsoid height".into(),
        (Some(_), _) => "3-D, altitude datum unknown".into(),
    };
    format!("{accuracy} · {dimension} · {} old", fix_age(fix.age_ms))
}
fn apply_station_fix(form: &mut Form, fix: &StationFix) {
    fill_measured(
        form,
        Coordinate {
            latitude: fix.latitude,
            longitude: fix.longitude,
            altitude_m: fix.altitude_m,
            accuracy_m: fix.accuracy_m,
            source: String::new(),
        },
        "station_gps",
    );
}
/// The live fix a row can copy: the station's own, or the rocket's. The pad
/// has none.
fn station_row(snapshot: &StationSnapshot, index: usize) -> Option<&StationFix> {
    match index {
        0 => snapshot.ground_station.as_ref(),
        1 => snapshot.rrls.as_ref(),
        ROCKET => snapshot.rocket.as_ref(),
        _ => None,
    }
}
/// What the station serves as the rocket position now, and from where.
fn rocket_source_label(fix: Option<&StationFix>) -> String {
    match fix {
        None => {
            "Rocket position served now: none (no GPS fix and no manual position for this mode)."
                .into()
        }
        Some(f) if f.manual => {
            "Rocket position served now: the manual position (no rocket GPS fix).".into()
        }
        Some(f) if f.stale => format!(
            "Rocket position served now: last rocket GPS fix, {} old (stale).",
            fix_age(f.age_ms)
        ),
        Some(f) => format!(
            "Rocket position served now: live rocket GPS, {} old.",
            fix_age(f.age_ms)
        ),
    }
}
fn device_copied_message(station: &str, age_ms: Option<u64>) -> String {
    let age = age_ms
        .filter(|age| *age >= 1_000)
        .map(|age| format!(" (fix {} old)", fix_age(age)))
        .unwrap_or_default();
    format!("{station} location copied from this device{age}. Save positions to share it.")
}
/// After a 409, rows the operator did not touch take the newly saved value and
/// edited rows keep their draft. Returns the edited stations whose saved value
/// also changed, so the operator knows they would replace someone else's edit.
fn merge_after_conflict(
    forms: &mut [Form],
    base: &[Option<Coordinate>],
    latest: &[Option<Coordinate>],
) -> Vec<&'static str> {
    let mut contested = Vec::new();
    for index in 0..forms.len().min(base.len()).min(latest.len()) {
        if !forms[index].dirty {
            forms[index] = Form::from_coordinate(latest[index].clone());
        } else if base[index] != latest[index] {
            contested.push(STATIONS[index]);
        }
    }
    contested
}

/// Every row's coordinate, or the first row's problem.
fn collect_rows(forms: &[Form; ROWS]) -> Result<[Option<Coordinate>; ROWS], String> {
    let mut rows: [Option<Coordinate>; ROWS] = std::array::from_fn(|_| None);
    for (index, form) in forms.iter().enumerate() {
        rows[index] = form.coordinate(STATIONS[index])?;
    }
    Ok(rows)
}

const LAUNCH_SITE: &str = "Launch site";

/// The launch site row's draft from the configured site.
fn site_form(site: Option<Site>) -> Form {
    let mut form = Form::from_coordinate(site.map(|s| Coordinate {
        latitude: s.lat_deg,
        longitude: s.lon_deg,
        altitude_m: Some(s.alt_msl_m),
        accuracy_m: None,
        source: "configured".into(),
    }));
    form.dirty = false;
    form
}
/// The launch site row as a site (None: cleared, the FC's compiled default),
/// or why it is not one. The FC needs an altitude above sea level.
fn site_of(form: &Form) -> Result<Option<Site>, String> {
    let Some(c) = form.coordinate(LAUNCH_SITE)? else {
        return Ok(None);
    };
    let alt_msl_m = c.altitude_m.ok_or_else(|| {
        format!("{LAUNCH_SITE}: enter the altitude in metres above sea level; the FC needs it.")
    })?;
    let site = Site {
        lat_deg: c.latitude,
        lon_deg: c.longitude,
        alt_msl_m,
    };
    launch_site::validate(&site).map_err(|e| format!("{LAUNCH_SITE}: {e}"))?;
    Ok(Some(site))
}
/// Whether saving `next` changes the configured site.
fn site_changes(configured: Option<Site>, next: Option<Site>) -> bool {
    let same = |a: f64, b: f64| (a - b).abs() <= 1e-7;
    match (configured, next) {
        (None, None) => false,
        (Some(a), Some(b)) => {
            !(same(a.lat_deg, b.lat_deg)
                && same(a.lon_deg, b.lon_deg)
                && same(a.alt_msl_m, b.alt_msl_m))
        }
        _ => true,
    }
}
/// Fills the launch site draft from this device. A device that reports no
/// altitude leaves the altitude already in the draft.
fn apply_site_location(form: &mut Form, result: LocationResult) -> Result<Option<u64>, String> {
    let altitude = form.altitude.clone();
    let age = apply_location(form, result)?;
    if form.altitude.trim().is_empty() {
        form.altitude = altitude;
    }
    Ok(age)
}
/// How the launch site row describes itself: saved values are "Configured"
/// (the station keeps only the numbers), a draft says where it came from.
fn site_describe(form: &Form) -> String {
    if !form.dirty && !form.is_empty() {
        "Configured".into()
    } else if form.is_empty() && !form.dirty {
        "Not set: the FC uses its compiled default".into()
    } else {
        form.describe()
    }
}
/// The confirmation before a save that changes the launch site: what the
/// FC is sent, where the values came from (with the accuracy), and what it
/// means for the FC.
fn site_confirm_lines(next: Option<Site>, form: &Form) -> Vec<String> {
    let request = match next {
        Some(site) => launch_site::Request::Set(site),
        None => launch_site::reset_request(),
    };
    let mut lines = launch_site::confirm_lines(&request);
    if next.is_some() {
        lines.insert(
            1,
            format!("{}.", form.describe().trim_end_matches(" · not saved yet")),
        );
        if form.source == "device_location" {
            lines.insert(
                2,
                "A phone's altitude may be above the ellipsoid rather than sea level: check it before saving.".into(),
            );
        }
    }
    lines.push("The other station locations are saved with it.".into());
    lines
}
/// The FC's side of the site, from `GET /api/fc/launch-site`.
fn site_status_text(status: &launch_site::Status) -> String {
    let default = status
        .compiled_default
        .map(|s| s.label())
        .unwrap_or_else(|| "—".into());
    let reported = status
        .fc_reported
        .map(|s| s.label())
        .unwrap_or_else(|| "—".into());
    format!(
        "{}. Compiled default: {default}. FC reports: {reported}.",
        launch_site::state_label(status)
    )
}

#[component]
pub(crate) fn StationPositionsAdmin() -> Element {
    let view_key = super::station_mode_observer::view_key();
    rsx! {for key in [view_key] { StationPositionsEditor {key:"{key}"} }}
}
#[component]
fn StationPositionsEditor() -> Element {
    let requests = super::station_settings_request::use_factory();
    let mut forms = use_signal(|| std::array::from_fn::<Form, ROWS, _>(|_| Form::default()));
    let mut base = use_signal(|| std::array::from_fn::<Option<Coordinate>, ROWS, _>(|_| None));
    let mut rocket_mode = use_signal(default_rocket_mode);
    let mut revision = use_signal(|| 0u64);
    let mut saved_meta = use_signal(|| None::<(i64, String)>);
    let mut loaded = use_signal(|| false);
    let mut busy = use_signal(|| false);
    let mut locating = use_signal(|| None::<usize>);
    let mut message = use_signal(String::new);
    let mut site = use_signal(Form::default);
    let mut site_base = use_signal(|| None::<Site>);
    let mut site_supported = use_signal(|| false);
    let mut site_status = use_signal(|| None::<launch_site::Status>);
    // A save that changes the launch site waits for this confirmation.
    let mut confirming = use_signal(|| None::<(Update, Vec<String>)>);
    use_future(move || async move {
        loop {
            if *site_supported.peek()
                && super::dashboard_page_visible()
                && let Ok(next) = http_get_json::<launch_site::Status>(launch_site::PATH).await
                && site_status.peek().as_ref() != Some(&next)
            {
                site_status.set(Some(next));
            }
            sleep_ms(5_000).await;
        }
    });
    // The same station positions the map polls, so the two always agree.
    let mut stations = use_signal(StationSnapshot::default);
    use_future(move || async move {
        loop {
            if super::dashboard_page_visible()
                && let Ok(next) = http_get_json::<StationSnapshot>(STATUS_PATH).await
                && *stations.peek() != next
            {
                stations.set(next);
            }
            sleep_ms(STATION_POLL_MS).await;
        }
    });
    let mut apply_document = move |d: Document| {
        forms.set(d.rows().map(Form::from_coordinate));
        base.set(d.rows());
        rocket_mode.set(d.rocket_mode.clone());
        revision.set(d.revision);
        saved_meta.set(
            d.updated_at_ms
                .map(|at| (at, d.updated_by.clone().unwrap_or_default())),
        );
        site.set(site_form(d.launch_site));
        site_base.set(d.launch_site);
        site_supported.set(d.launch_site_supported);
        loaded.set(true);
    };
    use_future(move || async move {
        match http_get_json::<Document>("/api/station_positions").await {
            Ok(d) => apply_document(d),
            Err(e) => message.set(e),
        }
    });
    let mut submit = move |request: Update| {
        let from = format!("saved positions (revision {})", request.expected_revision);
        let (_, to) = crate::telemetry_dashboard::setting_confirm::json_diff(
            &serde_json::json!({}),
            &serde_json::json!({
                "ground station": request.ground_station,
                "rrls": request.rrls,
                "pad": request.pad,
                "rocket": request.rocket,
                "rocket mode": request.rocket_mode,
            }),
        );
        // A launch-site change asked in its own dialog first.
        let own_dialog = request.launch_site.is_some();
        busy.set(true);
        spawn(async move {
            let asked = if own_dialog {
                Some(
                    crate::telemetry_dashboard::setting_confirm::confirmed_elsewhere(
                        "station_locations",
                        from,
                        to,
                    ),
                )
            } else {
                crate::telemetry_dashboard::setting_confirm::ask("station_locations", from, to)
                    .await
            };
            let Some(asked) = asked else {
                busy.set(false);
                return;
            };
            let result = requests
                .post::<Update, Document>("/api/station_positions", &request)
                .await;
            if !requests.current() {
                return;
            }
            match result {
                Ok(d) => {
                    asked.record();
                    apply_document(d);
                    message.set("Station positions saved.".into())
                }
                Err(e) if e.starts_with("HTTP 409") => {
                    match http_get_json::<Document>("/api/station_positions").await {
                                    Ok(latest)=>{
                                        let contested={let mut f=forms.write();merge_after_conflict(&mut f[..],&base.read()[..],&latest.rows())};
                                        base.set(latest.rows());revision.set(latest.revision);
                                        if !site.peek().dirty {site.set(site_form(latest.launch_site));}
                                        site_base.set(latest.launch_site);
                                        saved_meta.set(latest.updated_at_ms.map(|at|(at,latest.updated_by.clone().unwrap_or_default())));
                                        message.set(if contested.is_empty(){
                                            "Positions were changed elsewhere. Rows you did not edit now show the newly saved values; your edits are kept. Save again to apply them.".into()
                                        }else{
                                            format!("{} was also changed elsewhere. Your draft is kept; Save again to replace it, or Reload to discard your draft.",contested.join(" and "))
                                        });
                                    }
                                    Err(_)=>message.set("Positions were changed elsewhere. Reload before saving; your draft is kept until then.".into()),
                                }
                }
                Err(e) => message.set(e),
            }
            busy.set(false);
        });
    };
    let saved_text = saved_meta.read().as_ref().map(|(at, by)| {
        let age = format_age(wall_now_ms() - at);
        if by.is_empty() {
            format!("Last saved {age}.")
        } else {
            format!("Last saved {age} by {by}.")
        }
    });
    rsx! {
        style {{include_str!("station_positions_admin.css")}}
        section {class:"station-positions-admin","aria-label":"Station locations",
            h2 {"Station locations"}
            p {class:"station-location-hint","Saved fallbacks for maps and antenna alignment. Fresh station GPS takes precedence. The pad is the proximity lock’s geofence centre. The launch site is sent to the FC. The rocket position is used when the rocket mode says so (by default when there is no rocket GPS fix); it is shown on maps and used for aiming, never for flight decisions. “Use live … GPS” copies the fix the station reports (the one on the map); “Use this device’s location” asks the phone or computer showing this page."}
            if let Some(text) = saved_text { p {class:"station-location-hint","{text}"} }
            div {class:"station-location-grid",
                for index in 0..ROWS {
                    // The FC launch site, beside the pad (primary station only).
                    if index == ROCKET && *site_supported.read() {
                        fieldset {disabled:*busy.read()||!*loaded.read(),"data-position-row":"LaunchSite",
                            legend {"{LAUNCH_SITE}"}
                            p {class:"station-location-hint","data-launch-site-hint":"","The FC’s launch site: the centre of its GPS acceptance window (±1°) and altitude window. The station sends it to the FC until the FC reports it. Clear returns the FC to its compiled default."}
                            label {"Latitude (°)" crate::telemetry_dashboard::settings::number_field::NumberWithUnit { quiet: true, optional: true, value: site.read().latitude.clone(), oninput: move |raw: String| {let mut f=site.write();f.latitude=raw;f.edited();} }}
                            label {"Longitude (°)" crate::telemetry_dashboard::settings::number_field::NumberWithUnit { quiet: true, optional: true, value: site.read().longitude.clone(), oninput: move |raw: String| {let mut f=site.write();f.longitude=raw;f.edited();} }}
                            // Typing the altitude keeps where the latitude and
                            // longitude came from (and their accuracy).
                            label {"Altitude (m above sea level)" crate::telemetry_dashboard::settings::number_field::NumberWithUnit { quiet: true, optional: true, value: site.read().altitude.clone(), oninput: move |raw: String| {let mut f=site.write();f.altitude=raw;f.dirty=true;} }}
                            p {class:"station-location-source","data-station":"LaunchSite",{site_describe(&site.read())}}
                            if let Some(status) = site_status.read().as_ref() {
                                p {class:"station-location-live","data-launch-site-state":"",{site_status_text(status)}}
                            }
                            div {class:"station-location-actions",
                                button {onclick:move |_|{
                                    busy.set(true);locating.set(Some(SITE_ROW));
                                    message.set(format!("Requesting this device’s location for the {}…",LAUNCH_SITE.to_lowercase()));
                                    spawn(async move {
                                        let result=device_location_bounded().await;
                                        let applied={let mut f=site.write();apply_site_location(&mut f,result)};
                                        message.set(match applied {
                                            Ok(age)=>device_copied_message(LAUNCH_SITE,age),
                                            Err(e)=>e,
                                        });
                                        locating.set(None);busy.set(false);
                                    });
                                },
                                    if *locating.read()==Some(SITE_ROW) {"Locating this device…"} else {"Use this device’s location"}
                                }
                                button {onclick:move |_|{site.set(Form{dirty:true,..Form::default()});message.set(format!("{LAUNCH_SITE} cleared in draft. Save to return the FC to its compiled default."));},"Clear"}
                            }
                        }
                    }
                    fieldset {disabled:*busy.read()||!*loaded.read(),"data-position-row":"{STATIONS[index]}",
                        legend {{STATIONS[index]}}
                        if index == PAD {
                            p {class:"station-location-hint","data-pad-hint":"","The proximity lock measures distance to this point. While it is not set and the lock is on, the station only warns: distance can't be checked."}
                        }
                        label {"Latitude (°)" crate::telemetry_dashboard::settings::number_field::NumberWithUnit { quiet: true, optional: true, value: forms.read()[index].latitude.clone(), oninput: move |raw: String| {let mut f=forms.write();f[index].latitude=raw;f[index].edited();} }}
                        label {"Longitude (°)" crate::telemetry_dashboard::settings::number_field::NumberWithUnit { quiet: true, optional: true, value: forms.read()[index].longitude.clone(), oninput: move |raw: String| {let mut f=forms.write();f[index].longitude=raw;f[index].edited();} }}
                        label {"Altitude (m, optional)" crate::telemetry_dashboard::settings::number_field::NumberWithUnit { quiet: true, optional: true, value: forms.read()[index].altitude.clone(), oninput: move |raw: String| {let mut f=forms.write();f[index].altitude=raw;f[index].edited();} }}
                        p {class:"station-location-source","data-station":"{STATIONS[index]}",{forms.read()[index].describe()}}
                        if index == ROCKET {
                            p {class:"station-location-live","data-rocket-source":"",{rocket_source_label(stations.read().rocket.as_ref())}}
                            label {"Rocket mode"
                                select {"data-rocket-mode":"",value:"{rocket_mode}",onchange:move|e|rocket_mode.set(e.value()),
                                    for (value, text) in ROCKET_MODES {
                                        option {value:"{value}",selected:*rocket_mode.read()==value,"{text}"}
                                    }
                                }
                            }
                        }
                        if index != PAD {
                            {
                                let live=live_station_fix(station_row(&stations.read(),index),STATIONS[index]);
                                let what=if index == ROCKET {"rocket"} else {"station"};
                                let status=match &live {Ok(fix)=>format!("Live {what} GPS: {}",station_fix_summary(fix)),Err(reason)=>format!("Live {what} GPS unavailable: {reason}")};
                                rsx!{p {class:"station-location-live","data-station":"{STATIONS[index]}","{status}"}}
                            }
                        }
                        div {class:"station-location-actions",
                            if index != PAD { button {disabled:live_station_fix(station_row(&stations.read(),index),STATIONS[index]).is_err(),onclick:move |_|{
                                busy.set(true);
                                spawn(async move {
                                    // Re-read so the copied fix is the current one, not the last poll.
                                    if let Ok(next)=http_get_json::<StationSnapshot>(STATUS_PATH).await { stations.set(next); }
                                    let live=live_station_fix(station_row(&stations.read(),index),STATIONS[index]);
                                    message.set(match live {
                                        Ok(fix)=>{
                                            apply_station_fix(&mut forms.write()[index],&fix);
                                            format!("{} location copied from its live GPS ({}). Save positions to share it.",STATIONS[index],station_fix_summary(&fix))
                                        }
                                        Err(reason)=>reason,
                                    });
                                    busy.set(false);
                                });
                            },if index == ROCKET {"Use live rocket GPS"} else {"Use live station GPS"}} }
                            button {onclick:move |_|{
                                busy.set(true);locating.set(Some(index));
                                message.set(format!("Requesting this device’s location for {}…",STATIONS[index]));
                                spawn(async move {
                                    // Dropping this task (page closed) also drops the request.
                                    let result=device_location_bounded().await;
                                    let applied={let mut f=forms.write();apply_location(&mut f[index],result)};
                                    message.set(match applied {
                                        Ok(age)=>device_copied_message(STATIONS[index],age),
                                        Err(e)=>e,
                                    });
                                    locating.set(None);busy.set(false);
                                });
                            },
                                if *locating.read()==Some(index) {"Locating this device…"} else {"Use this device’s location"}
                            }
                            button {onclick:move |_|{let mut f=forms.write();f[index]=Form{dirty:true,..Form::default()};message.set(format!("{} position cleared in draft. Save to apply.",STATIONS[index]));},"Clear"}
                        }
                    }
                }
            }
            p {role:"status","{message}"}
            if let Some((request, lines)) = confirming() {
                div {class:"station-location-confirm-backdrop",
                    div {class:"station-location-confirm",role:"dialog","aria-modal":"true","aria-labelledby":"station-location-confirm-title","data-launch-site-confirm":"",
                        h3 {id:"station-location-confirm-title",
                            if request.launch_site==Some(None) {"Reset the FC launch site?"} else {"Change the FC launch site?"}
                        }
                        for (n, line) in lines.iter().enumerate() { p {key:"{n}","{line}"} }
                        div {class:"station-location-actions",
                            button {onmounted:move|event|async move{let _=event.data().set_focus(true).await;},onclick:move |_|{confirming.set(None);message.set("Not saved: the launch site change was cancelled.".into());},"Cancel"}
                            button {onclick:move |_|{confirming.set(None);submit(request.clone());},
                                if request.launch_site==Some(None) {"Save and reset the launch site"} else {"Save and send to the FC"}
                            }
                        }
                    }
                }
            }
            div {class:"station-location-actions",
                button {disabled:*busy.read(),onclick:move |_|{busy.set(true);spawn(async move{match http_get_json::<Document>("/api/station_positions").await{
                    Ok(d)=>{apply_document(d);message.set("Saved positions loaded.".into())},Err(e)=>message.set(e)}busy.set(false);});},"Reload"}
                button {disabled:*busy.read()||!*loaded.read(),onclick:move |_|{
                    let current=forms.read().clone();
                    let rows=collect_rows(&current);
                    let rows=match rows{Ok(rows)=>rows,Err(e)=>{message.set(e);return;}};
                    let mut request=Update::from_rows(*revision.read(),rows,rocket_mode.read().clone());
                    if *site_supported.peek() {
                        let draft=site.peek().clone();
                        let next=match site_of(&draft){Ok(next)=>next,Err(e)=>{message.set(e);return;}};
                        if site_changes(*site_base.peek(),next) {
                            request.launch_site=Some(next);
                            confirming.set(Some((request,site_confirm_lines(next,&draft))));
                            return;
                        }
                    }
                    submit(request);
                },"Save positions"}
            }
        }
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    fn coordinate(lat: f64, lon: f64) -> Coordinate {
        Coordinate {
            latitude: lat,
            longitude: lon,
            altitude_m: None,
            accuracy_m: None,
            source: "manual".into(),
        }
    }
    #[test]
    fn the_pad_and_manual_rocket_are_saved_with_the_rocket_mode() {
        let document: Document = serde_json::from_str(
            r#"{"version":1,"revision":3,"ground_station":null,"rrls":null,"pad":{"latitude":31.05,"longitude":-102.02,"altitude_m":null,"accuracy_m":null,"source":"manual"},"rocket":null,"rocket_mode":"manual","updated_at_ms":null,"updated_by":null}"#,
        )
        .unwrap();
        assert_eq!(document.rows()[PAD].as_ref().unwrap().latitude, 31.05);
        assert_eq!(document.rocket_mode, "manual");
        // A document from before the pad existed: no pad, auto mode.
        let old: Document =
            serde_json::from_str(r#"{"revision":1,"ground_station":null,"rrls":null}"#).unwrap();
        assert!(old.rows()[PAD].is_none() && old.rows()[ROCKET].is_none());
        assert_eq!(old.rocket_mode, "auto");
        // Every row is sent with the mode.
        let mut forms: [Form; ROWS] = std::array::from_fn(|_| Form::default());
        forms[PAD] = Form::from_coordinate(Some(coordinate(31.05, -102.02)));
        forms[ROCKET].latitude = "31.06".into();
        forms[ROCKET].longitude = "-102.02".into();
        forms[ROCKET].edited();
        let rows = collect_rows(&forms).unwrap();
        let body = serde_json::to_value(Update::from_rows(3, rows, "auto".into())).unwrap();
        assert_eq!(body["pad"]["latitude"], 31.05);
        assert_eq!(body["rocket"]["latitude"], 31.06);
        assert_eq!(body["rocket"]["source"], "manual");
        assert_eq!(body["rocket_mode"], "auto");
        assert!(body["ground_station"].is_null() && body["rrls"].is_null());
        // A bad row names itself.
        forms[PAD].longitude = "200".into();
        assert!(collect_rows(&forms).unwrap_err().starts_with("Pad:"));
        // The modes offered are the station's three.
        let values: Vec<&str> = ROCKET_MODES.iter().map(|(v, _)| *v).collect();
        assert_eq!(values, ["auto", "manual", "gps"]);
    }
    #[test]
    fn the_pads_device_location_is_saved_with_its_accuracy_and_a_denial_saves_nothing() {
        let mut forms: [Form; ROWS] = std::array::from_fn(|_| Form::default());
        // Denied: the draft and the body stay as they were.
        let before = collect_rows(&forms).unwrap();
        assert!(
            apply_location(
                &mut forms[PAD],
                LocationResult::failure(LocationFailure::Denied)
            )
            .unwrap_err()
            .contains("permission")
        );
        assert_eq!(collect_rows(&forms).unwrap(), before);
        // Granted: the pad row says where it came from and how accurate it is.
        let fix: LocationResult = serde_json::from_str(
            r#"{"coordinate":{"latitude":31.0501,"longitude":-102.0202,"altitude_m":null,"accuracy_m":7.6,"source":"device_location"}}"#,
        )
        .unwrap();
        let age = apply_location(&mut forms[PAD], fix).unwrap();
        assert_eq!(
            device_copied_message(STATIONS[PAD], age),
            "Pad location copied from this device. Save positions to share it."
        );
        assert_eq!(
            forms[PAD].describe(),
            "From device location, ±8 m · not saved yet"
        );
        let body = serde_json::to_value(Update::from_rows(
            4,
            collect_rows(&forms).unwrap(),
            "auto".into(),
        ))
        .unwrap();
        assert_eq!(body["pad"]["latitude"], 31.0501);
        assert_eq!(body["pad"]["accuracy_m"], 7.6);
        assert_eq!(body["pad"]["source"], "device_location");
        // An unchanged launch site is not sent at all.
        assert!(body.get("launch_site").is_none());
    }
    #[test]
    fn the_launch_site_row_needs_an_altitude_and_is_sent_only_when_it_changes() {
        let configured = Site {
            lat_deg: 31.758,
            lon_deg: -102.046,
            alt_msl_m: 890.0,
        };
        let document: Document = serde_json::from_str(
            r#"{"revision":2,"ground_station":null,"rrls":null,"launch_site":{"lat_deg":31.758,"lon_deg":-102.046,"alt_msl_m":890.0},"launch_site_supported":true}"#,
        )
        .unwrap();
        assert_eq!(document.launch_site, Some(configured));
        assert!(document.launch_site_supported);
        // An older or RRLS document has no launch site row.
        let old: Document =
            serde_json::from_str(r#"{"revision":1,"ground_station":null,"rrls":null}"#).unwrap();
        assert!(!old.launch_site_supported && old.launch_site.is_none());
        let mut form = site_form(Some(configured));
        assert_eq!(site_describe(&form), "Configured");
        assert_eq!(site_of(&form).unwrap(), Some(configured));
        assert!(!site_changes(Some(configured), site_of(&form).unwrap()));
        // This device: latitude and longitude from the fix; it reports no
        // altitude, so the altitude in the draft stays.
        let fix: LocationResult = serde_json::from_str(
            r#"{"coordinate":{"latitude":31.7601,"longitude":-102.0455,"altitude_m":null,"accuracy_m":4.2,"source":"device_location"}}"#,
        )
        .unwrap();
        apply_site_location(&mut form, fix).unwrap();
        assert_eq!(form.altitude, "890");
        assert_eq!(
            site_describe(&form),
            "From device location, ±4 m · not saved yet"
        );
        let next = site_of(&form).unwrap();
        assert!(site_changes(Some(configured), next));
        // The confirmation says what is sent and where it came from.
        let lines = site_confirm_lines(next, &form);
        assert!(
            lines[0].starts_with("Send the FC launch site 31.760100°"),
            "{lines:?}"
        );
        assert_eq!(lines[1], "From device location, ±4 m.");
        assert!(lines[2].contains("altitude"));
        assert!(lines.last().unwrap().contains("other station locations"));
        let mut update = Update::from_rows(2, std::array::from_fn(|_| None), "auto".into());
        update.launch_site = Some(next);
        let body = serde_json::to_value(&update).unwrap();
        assert_eq!(body["launch_site"]["alt_msl_m"], 890.0);
        // Without an altitude, or outside the FC's limits, it is refused here.
        form.altitude = String::new();
        assert!(site_of(&form).unwrap_err().contains("altitude"));
        form.altitude = "9500".into();
        assert!(
            site_of(&form)
                .unwrap_err()
                .starts_with("Launch site: Altitude")
        );
        // Cleared: a reset, sent as null.
        let cleared = Form {
            dirty: true,
            ..Form::default()
        };
        assert_eq!(site_of(&cleared).unwrap(), None);
        assert!(site_changes(Some(configured), None));
        assert!(!site_changes(None, None));
        update.launch_site = Some(None);
        assert!(serde_json::to_value(&update).unwrap()["launch_site"].is_null());
        assert!(site_confirm_lines(None, &cleared)[0].contains("compiled default"));
        assert_eq!(
            site_describe(&Form::default()),
            "Not set: the FC uses its compiled default"
        );
    }
    #[test]
    fn the_rocket_row_says_where_the_served_position_comes_from() {
        let snapshot: StationSnapshot = serde_json::from_str(
            r#"{"rocket":{"latitude":31.0,"longitude":-102.0,"age_ms":0,"stale":false,"source":"Saved rocket (manual)","manual":true},"ground_station":null,"rrls":null,"pad":{"latitude":31.05,"longitude":-102.02,"age_ms":0,"stale":false,"source":"Saved Pad (manual)","manual":true}}"#,
        )
        .unwrap();
        assert_eq!(
            rocket_source_label(snapshot.rocket.as_ref()),
            "Rocket position served now: the manual position (no rocket GPS fix)."
        );
        // The manual position is never offered as live GPS to copy, and the
        // pad row has no live source.
        assert!(live_station_fix(station_row(&snapshot, ROCKET), STATIONS[ROCKET]).is_err());
        assert!(station_row(&snapshot, PAD).is_none());
        let gps = StationFix {
            manual: false,
            ..live(2_000)
        };
        assert_eq!(
            rocket_source_label(Some(&gps)),
            "Rocket position served now: live rocket GPS, 2 s old."
        );
        assert!(rocket_source_label(None).contains("none"));
    }
    #[test]
    fn coordinates_require_a_complete_valid_pair_and_clear_explicitly() {
        assert!(Form::default().coordinate("GS").unwrap().is_none());
        let mut form = Form {
            latitude: "43.0".into(),
            longitude: "-78.8".into(),
            ..Default::default()
        };
        assert_eq!(form.coordinate("GS").unwrap().unwrap().source, "manual");
        for bad in [
            "NaN", "inf", "91", "-90.5", "1e2", "4 3", "1,234.5", "1.234,5",
        ] {
            form.latitude = bad.into();
            assert!(form.coordinate("GS").is_err(), "{bad}");
        }
        form.latitude = "43.0".into();
        form.longitude = String::new();
        assert!(form.coordinate("GS").unwrap_err().contains("both"));
        form.longitude = "180.1".into();
        assert!(form.coordinate("GS").is_err());
        form.longitude = "-180".into();
        form.altitude = "200000".into();
        assert!(form.coordinate("GS").unwrap_err().contains("altitude"));
    }
    #[test]
    fn decimal_commas_degree_signs_and_typographic_minus_are_accepted() {
        assert_eq!(parse_decimal(" 43,0215 "), Some(43.0215));
        assert_eq!(parse_decimal("−78.82°"), Some(-78.82));
        assert_eq!(parse_decimal("+12"), Some(12.0));
        assert_eq!(parse_decimal("1,2,3"), None);
        assert_eq!(parse_decimal(""), None);
        let form = Form {
            latitude: "43,5".into(),
            longitude: "-78,25".into(),
            altitude: "190,5".into(),
            ..Default::default()
        };
        let c = form.coordinate("RRLS").unwrap().unwrap();
        assert_eq!(
            (c.latitude, c.longitude, c.altitude_m),
            (43.5, -78.25, Some(190.5))
        );
    }
    #[test]
    fn device_location_fills_only_the_draft_and_typing_makes_it_manual() {
        let mut form = Form::default();
        let fix = Coordinate {
            accuracy_m: Some(12.4),
            altitude_m: Some(f64::NAN),
            source: "device_location".into(),
            ..coordinate(43.02, -78.82)
        };
        apply_location(
            &mut form,
            LocationResult {
                coordinate: Some(fix),
                ..Default::default()
            },
        )
        .unwrap();
        assert!(form.dirty);
        assert_eq!(
            form.describe(),
            "From device location, ±12 m · not saved yet"
        );
        let saved = form.coordinate("GS").unwrap().unwrap();
        assert_eq!(saved.source, "device_location");
        assert_eq!(saved.accuracy_m, Some(12.4));
        assert_eq!(saved.altitude_m, None);
        form.latitude = "43.03".into();
        form.edited();
        let saved = form.coordinate("GS").unwrap().unwrap();
        assert_eq!((saved.source.as_str(), saved.accuracy_m), ("manual", None));
        // Errors and impossible fixes leave the draft untouched.
        let before = form.clone();
        let err = apply_location(
            &mut form,
            LocationResult::failed("Location permission was denied."),
        );
        assert_eq!(err.unwrap_err(), "Location permission was denied.");
        let bogus = LocationResult {
            coordinate: Some(coordinate(95.0, 0.0)),
            ..Default::default()
        };
        assert!(apply_location(&mut form, bogus).is_err());
        assert!(form == before);
    }
    #[test]
    fn conflict_keeps_edited_rows_and_refreshes_untouched_rows() {
        let base = [Some(coordinate(43.0, -78.8)), None];
        let latest = [Some(coordinate(43.0, -78.8)), Some(coordinate(42.9, -78.7))];
        let mut forms = [Form::from_coordinate(base[0].clone()), Form::default()];
        forms[0].latitude = "43.1".into();
        forms[0].edited();
        assert!(merge_after_conflict(&mut forms, &base, &latest).is_empty());
        assert_eq!(forms[0].latitude, "43.1");
        assert_eq!(forms[1].latitude, "42.9");
        assert!(!forms[1].dirty);
        // Both sides edited the RRLS row: the draft stays and the row is reported.
        let changed = [latest[0].clone(), Some(coordinate(42.8, -78.6))];
        forms[1].longitude = "-78.5".into();
        forms[1].edited();
        assert_eq!(
            merge_after_conflict(&mut forms, &latest, &changed),
            vec!["RRLS"]
        );
        assert_eq!(forms[1].longitude, "-78.5");
    }
    fn live(age_ms: u64) -> StationFix {
        StationFix {
            latitude: 43.0012,
            longitude: -78.7891,
            altitude_m: Some(181.5),
            altitude_reference: Some("mean_sea_level".into()),
            accuracy_m: Some(2.6),
            age_ms,
            source: "GroundStation GPS".into(),
            ..Default::default()
        }
    }
    #[test]
    fn live_station_gps_is_offered_only_for_a_fresh_fix() {
        assert!(live_station_fix(Some(&live(800)), "GroundStation").is_ok());
        assert_eq!(
            live_station_fix(None, "RRLS").unwrap_err(),
            "RRLS is not reporting a GPS position."
        );
        let saved = StationFix {
            manual: true,
            ..live(0)
        };
        assert!(
            live_station_fix(Some(&saved), "RRLS")
                .unwrap_err()
                .contains("saved position")
        );
        let stale = StationFix {
            stale: true,
            ..live(600_000)
        };
        assert_eq!(
            live_station_fix(Some(&stale), "GroundStation").unwrap_err(),
            "GroundStation's last GPS fix is 10 min old (stale)."
        );
        let bogus = StationFix {
            latitude: f64::NAN,
            ..live(0)
        };
        assert!(
            live_station_fix(Some(&bogus), "GroundStation")
                .unwrap_err()
                .contains("invalid")
        );
        // Each row reads its own station from the same snapshot the map uses.
        let snapshot: StationSnapshot = serde_json::from_str(
            r#"{"rocket":null,"ground_station":{"latitude":43.0,"longitude":-78.8,"altitude_m":180.0,"altitude_reference":"mean_sea_level","accuracy_m":3.0,"geoid_separation_m":-34.0,"age_ms":1200,"stale":false,"source":"GroundStation GPS","manual":false},"rrls":null,"rssi":null,"gpsd_configured":true}"#,
        )
        .unwrap();
        assert!(live_station_fix(station_row(&snapshot, 0), STATIONS[0]).is_ok());
        assert!(live_station_fix(station_row(&snapshot, 1), STATIONS[1]).is_err());
        assert_eq!(
            station_fix_summary(station_row(&snapshot, 0).unwrap()),
            "±3 m · 3-D, sea-level altitude · 1 s old"
        );
    }
    #[test]
    fn station_gps_fills_the_draft_with_its_accuracy_and_altitude() {
        let mut form = Form::from_coordinate(Some(coordinate(1.0, 2.0)));
        apply_station_fix(&mut form, &live(1_500));
        assert!(form.dirty);
        assert_eq!(
            (form.latitude.as_str(), form.longitude.as_str()),
            ("43.0012", "-78.7891")
        );
        assert_eq!(form.altitude, "181.5");
        assert_eq!(form.describe(), "From station GPS, ±3 m · not saved yet");
        let saved = form.coordinate("GroundStation").unwrap().unwrap();
        assert_eq!(saved.source, "station_gps");
        assert_eq!(
            (saved.accuracy_m, saved.altitude_m),
            (Some(2.6), Some(181.5))
        );
        let flat = StationFix {
            altitude_m: None,
            accuracy_m: None,
            ..live(130_000)
        };
        assert_eq!(
            station_fix_summary(&flat),
            "accuracy not reported · 2-D, no altitude · 2 min old"
        );
        apply_station_fix(&mut form, &flat);
        assert_eq!(form.altitude, "");
        // Typing over it makes it a manual entry again.
        form.edited();
        assert_eq!(form.coordinate("GS").unwrap().unwrap().source, "manual");
    }
    #[test]
    fn device_location_failures_explain_permission_timeout_and_unavailable_separately() {
        let decode = |json: &str| {
            serde_json::from_str::<LocationResult>(json)
                .unwrap()
                .error_message()
        };
        let denied = decode(r#"{"failure":"denied"}"#);
        let timeout = decode(r#"{"failure":"timeout"}"#);
        let unavailable = decode(r#"{"failure":"unavailable"}"#);
        assert!(denied.contains("permission"));
        assert!(
            timeout.contains("no location fix of its own")
                && timeout.contains("Use live station GPS")
        );
        assert!(unavailable.contains("location service is off"));
        assert!(decode(r#"{"failure":"insecure"}"#).contains("https://"));
        assert!(decode(r#"{"failure":"unsupported"}"#).contains("cannot share"));
        assert_ne!(denied, timeout);
        assert_ne!(timeout, unavailable);
        // Native services keep their own wording; nothing at all is still explained.
        assert_eq!(decode(r#"{"error":"GeoClue refused"}"#), "GeoClue refused");
        assert_eq!(
            decode("{}"),
            "This device did not provide valid coordinates."
        );
        let mut form = Form::default();
        assert_eq!(
            apply_location(&mut form, LocationResult::failure(LocationFailure::Timeout))
                .unwrap_err(),
            LocationFailure::Timeout.message()
        );
        assert!(form == Form::default());
        // A reused recent fix reports its age.
        let reused: LocationResult = serde_json::from_str(
            r#"{"coordinate":{"latitude":43.0,"longitude":-78.8,"altitude_m":null,"accuracy_m":15.0,"source":"device_location"},"age_ms":42000}"#,
        )
        .unwrap();
        let age = apply_location(&mut form, reused).unwrap();
        assert_eq!(
            device_copied_message("RRLS", age),
            "RRLS location copied from this device (fix 42 s old). Save positions to share it."
        );
        assert_eq!(
            device_copied_message("RRLS", Some(200)),
            "RRLS location copied from this device. Save positions to share it."
        );
    }
    #[test]
    fn saved_age_and_accuracy_labels_are_readable() {
        assert_eq!(format_age(5_000), "just now");
        assert_eq!(format_age(-5_000), "just now");
        assert_eq!(format_age(125_000), "2 min ago");
        assert_eq!(format_age(7_300_000), "2 h ago");
        assert_eq!(format_age(200_000_000), "2 d ago");
        assert_eq!(format_accuracy(1500.0), "1.5 km");
        assert_eq!(Form::default().describe(), "Not set");
        let manual = Form::from_coordinate(Some(coordinate(1.0, 2.0)));
        assert_eq!(manual.describe(), "Entered manually");
    }
}
