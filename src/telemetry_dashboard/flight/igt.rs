//! Integrated ground test (IGT): a real fill and motor fire on the stand while
//! the FC replays a recorded flight from its SD card (GroundStation26
//! `docs/integrated-ground-test.md`).
//!
//! This module is the client's single binding to the station's IGT contract:
//! where the station mode serves the ground-test presentation
//! (`mode_profile.ground_test`), the `IgtStatus` frame and `GET /api/igt`, the
//! prepare/confirm ticket routes, and how replayed (`SIM_SAMPLE`) data and the
//! `simulated` flag reach the UI. Everything here is presentation: the station
//! and the FC decide what is sent, accepted and fired.
use dioxus::prelude::*;
use serde::{Deserialize, Serialize};
use serde_json::Value;

/// The phrase the operator types to arm LIVE PYRO (the station checks it too).
pub(crate) const LIVE_PYRO_PHRASE: &str = "LIVE PYRO";
pub(crate) const STATUS_PATH: &str = "/api/igt";
pub(crate) const PREPARE_PATH: &str = "/api/igt/prepare";
pub(crate) const CONFIRM_PATH: &str = "/api/igt/confirm";
/// Ticket-only actions: the plain command path refuses them.
pub(crate) const ENTER: &str = "IgtEnter";
pub(crate) const LIVE_PYRO: &str = "IgtLivePyro";
/// Enter with the stand's thrust streamed to the FC (integrated ground test
/// only); ticketed like Enter.
pub(crate) const THRUST: &str = "IgtThrust";
/// Plain command path (with `IgtDryRun`, which needs no dialog).
pub(crate) const EXIT: &str = "IgtExit";
pub(crate) const BANNER_TITLE: &str = "INTEGRATED GROUND TEST — SIMULATED FLIGHT DATA";

/// Commands only the prepare/confirm routes may send.
pub(crate) fn ticket_only(cmd: &str) -> bool {
    matches!(cmd, ENTER | LIVE_PYRO | THRUST)
}

// ---------------------------------------------------------------------------
// IgtStatus (`GET /api/igt`, websocket `IgtStatus`)
// ---------------------------------------------------------------------------

/// The station's view of the FC ground-test status (FC BOARD_HEALTH word 14).
#[derive(Deserialize, Serialize, Clone, Debug, PartialEq, Default)]
#[serde(default)]
pub(crate) struct IgtStatus {
    /// The FC image was built with ground-test support.
    pub supported: bool,
    /// "off" | "validating" | "ready" | "sim" | "done" | "fault".
    pub fc_mode: String,
    pub live_pyro: bool,
    pub gps_simulated: bool,
    pub drogue_dry_run: bool,
    pub main_dry_run: bool,
    pub reason: u8,
    pub reason_text: String,
    pub station_mode_igt: bool,
    /// Wall time of the last FC report; null before the first one.
    pub updated_ms: Option<u64>,
    /// "ground_test" | "flight" | "unknown" (word 14 bit 7). Empty from an
    /// older station.
    pub fc_image: String,
    /// Launch (and GroundStationLaunch) refused: a ground-test image was seen
    /// in normal or test fire and no flight image has been reported since.
    pub launch_latched: bool,
    pub launch_latch_reason: Option<String>,
    /// Image warning or note for every view, or null.
    pub image_notice: Option<ImageNotice>,
    /// Ground-test presentation applies: integrated_ground_test, or HITL with
    /// the HITL ground-test replay on.
    pub igt_active: bool,
    pub mock_wet_dress: bool,
    pub hitl_replay: bool,
    /// FC SD card (BOARD_HEALTH word 6 bit 30, inverted); null before a report.
    pub sd_ready: Option<bool>,
    /// An `FcSdRetry` is waiting for the FC's SD task (word 6 bit 31).
    pub sd_retry_pending: bool,
    /// The thrust source's stream (live / fallback / stopped, acked batch,
    /// resends), as rows the station words; null unless the FC reports it.
    pub thrust_stream: Option<ThrustStream>,
}

/// `thrust_stream`: the station's state and its rows, shown as given.
#[derive(Deserialize, Serialize, Clone, Debug, PartialEq, Default)]
#[serde(default)]
pub(crate) struct ThrustStream {
    pub state: String,
    pub state_label: String,
    /// "ok" | "info" | "warning".
    pub level: String,
    pub rows: Vec<StatusRow>,
}

#[derive(Deserialize, Serialize, Clone, Debug, PartialEq, Default)]
#[serde(default)]
pub(crate) struct StatusRow {
    pub label: String,
    pub value: String,
    pub level: String,
}

impl ThrustStream {
    /// The rows to show: station text, cleaned and bounded.
    pub(crate) fn display_rows(&self) -> Vec<(String, String, &'static str)> {
        self.rows
            .iter()
            .take(12)
            .map(|r| {
                let level = match r.level.as_str() {
                    "warning" => "warning",
                    "ok" => "ok",
                    _ => "info",
                };
                (clean(&r.label, 60), clean(&r.value, 120), level)
            })
            .collect()
    }
}

/// `image_notice`: `{level: "warning" | "info", text}`.
#[derive(Deserialize, Serialize, Clone, Debug, PartialEq, Default)]
#[serde(default)]
pub(crate) struct ImageNotice {
    pub level: String,
    pub text: String,
}

pub(crate) static IGT_STATUS: GlobalSignal<Option<IgtStatus>> = Signal::global(|| None);

impl IgtStatus {
    pub(crate) fn mode(&self) -> &str {
        self.fc_mode.as_str()
    }
    pub(crate) fn ready(&self) -> bool {
        self.supported && self.mode() == "ready"
    }
    pub(crate) fn fault(&self) -> bool {
        self.mode() == "fault"
    }
    /// The FC's flight outputs come from the replay (or did, before landing).
    pub(crate) fn replaying_or_done(&self) -> bool {
        matches!(self.mode(), "sim" | "done")
    }
    pub(crate) fn mode_label(&self) -> &'static str {
        fc_mode_label(self.mode())
    }
    /// The reason in words: the station's text, else the documented code.
    pub(crate) fn reason_words(&self) -> Option<String> {
        let text = self.reason_text.trim();
        if !text.is_empty() {
            return Some(clean(text, 240));
        }
        reason_label(self.reason).map(str::to_owned)
    }
}

/// Station text shown in the UI: no control characters, bounded.
fn clean(text: &str, max: usize) -> String {
    text.chars()
        .filter(|c| !c.is_control())
        .take(max)
        .collect::<String>()
        .trim()
        .to_owned()
}

pub(crate) fn fc_mode_label(mode: &str) -> &'static str {
    match mode {
        "off" => "Off",
        "validating" => "Validating SD-card CSVs",
        "ready" => "Ready",
        "sim" => "SIM (replaying flight)",
        "done" => "Done (real sensors)",
        "fault" => "FAULT",
        _ => "no report",
    }
}

/// Reason codes, FC BOARD_HEALTH word 14 bits 12..15.
pub(crate) fn reason_label(code: u8) -> Option<&'static str> {
    Some(match code {
        1 => "SD card unavailable",
        2 => "CSV file missing",
        3 => "bad CSV header",
        4 => "CSV parse error or line too long",
        5 => "CSV time not increasing",
        6 => "CSV value out of range",
        7 => "CSV data too short",
        8 => "vehicle not stationary at Launch",
        9 => "reason 9 (unused)",
        10 => "SD ring underrun (info)",
        11 => "refused in the FC's current state",
        12 => "replay data ended before landing (info)",
        _ => return None,
    })
}

/// Ground-test presentation applies where the station's mode profile says
/// (`ground_test`: `always`, or `with_replay` while the station reports the
/// ground-test replay on, `igt_active`). A known mode wins over a stale
/// status; with no mode read yet the status decides.
pub(crate) fn active(mode_snapshot: &Value, status: Option<&IgtStatus>) -> bool {
    if mode_snapshot["effective_mode"].is_string() {
        super::mode_profile::ModeProfile::of_snapshot(mode_snapshot)
            .is_some_and(|p| p.ground_test_applies(status.is_some_and(|s| s.igt_active)))
    } else {
        status.is_some_and(|s| s.igt_active || s.station_mode_igt)
    }
}

pub(crate) fn current_active() -> bool {
    active(
        &super::station_mode::current_snapshot(),
        IGT_STATUS.read().as_ref(),
    )
}

/// Stand presentation (thrust cards, the GSE panel at every phase): a test
/// fire, or an integrated ground test, which fires on the stand too. The AV
/// bay and flight panels follow the layout, which shows them in IGT as in
/// normal flight.
pub(crate) fn shows_stand_panels(layout_test_fire: bool) -> bool {
    layout_test_fire || current_active()
}

/// The FC is feeding (or fed) replayed data into its flight logic while the
/// station is in IGT.
pub(crate) fn current_simulated_flight() -> bool {
    current_active()
        && IGT_STATUS
            .read()
            .as_ref()
            .is_some_and(IgtStatus::replaying_or_done)
}

/// Store a status from the websocket or `/api/igt`, and reset the replayed
/// GPS track when a new run starts.
pub(crate) fn apply_status(status: IgtStatus) {
    if matches!(status.mode(), "off" | "validating" | "ready") {
        sim_track::clear();
    }
    sim_track::set_gps_simulated(Some(status.gps_simulated));
    if IGT_STATUS.peek().as_ref() != Some(&status) {
        *IGT_STATUS.write() = Some(status);
    }
}

// ---------------------------------------------------------------------------
// Banner
// ---------------------------------------------------------------------------

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Pyro {
    DryRun,
    Live,
    Unknown,
}

#[derive(Clone, Debug, PartialEq)]
pub(crate) struct Banner {
    pub title: &'static str,
    /// "FC IGT: Ready".
    pub fc: String,
    pub pyro: Pyro,
    pub pyro_text: &'static str,
    /// "GPS: simulated" / "GPS: real" / "GPS: unknown".
    pub gps: &'static str,
    /// FC fault, or a flight image without ground-test support.
    pub fault: Option<String>,
    /// Informational reason or recorded dry-run events.
    pub notes: Vec<String>,
}

/// The banner, only while IGT presentation applies.
pub(crate) fn banner(active: bool, status: Option<&IgtStatus>) -> Option<Banner> {
    if !active {
        return None;
    }
    let Some(s) = status else {
        return Some(Banner {
            title: BANNER_TITLE,
            fc: "FC IGT: no report yet".into(),
            pyro: Pyro::Unknown,
            pyro_text: "Pyros: unknown",
            gps: "GPS: unknown",
            fault: None,
            notes: Vec::new(),
        });
    };
    let pyro = if s.live_pyro {
        Pyro::Live
    } else {
        Pyro::DryRun
    };
    let fault = if s.fc_image == "flight" || (!s.supported && s.updated_ms.is_some()) {
        Some(
            "FC has no ground-test support (flight image). Enter and the IGT Launch are refused."
                .into(),
        )
    } else if s.fault() {
        Some(format!(
            "FC IGT fault: {}",
            s.reason_words()
                .unwrap_or_else(|| format!("reason {}", s.reason))
        ))
    } else {
        None
    };
    let mut notes = Vec::new();
    if !s.fault() && s.reason != 0 {
        if let Some(words) = s.reason_words() {
            notes.push(format!("FC note: {words}"));
        }
    }
    if s.drogue_dry_run {
        notes.push("Drogue dry-run recorded (not fired)".into());
    }
    if s.main_dry_run {
        notes.push("Main dry-run recorded (not fired)".into());
    }
    Some(Banner {
        title: BANNER_TITLE,
        fc: format!("FC IGT: {}", s.mode_label()),
        pyro,
        pyro_text: match pyro {
            Pyro::Live => "LIVE PYRO ARMED — drogue and main charges WILL FIRE",
            _ => "Pyros: DRY-RUN (logged, not fired)",
        },
        gps: if s.gps_simulated {
            "GPS: simulated"
        } else {
            "GPS: real"
        },
        fault,
        notes,
    })
}

// ---------------------------------------------------------------------------
// FC image notice and the Launch latch (section 7.1)
// ---------------------------------------------------------------------------

/// The station's latch text, used when a latched status carries none.
pub(crate) const LATCH_REASON: &str = "FC is running a ground-test image (dry-run capable): Launch is blocked until the FC reports a flight image";

#[derive(Clone, Debug, PartialEq)]
pub(crate) struct NoticeView {
    /// Warning bar; otherwise an unobtrusive note.
    pub warning: bool,
    pub text: String,
}

/// The image notice to show on every view, in any station mode. Unknown
/// levels show as a note; empty text shows nothing.
pub(crate) fn image_notice(status: Option<&IgtStatus>) -> Option<NoticeView> {
    let notice = status?.image_notice.as_ref()?;
    let text = clean(&notice.text, 400);
    (!text.is_empty()).then(|| NoticeView {
        warning: notice.level.eq_ignore_ascii_case("warning"),
        text,
    })
}

/// Why Launch is latched closed, or None.
pub(crate) fn launch_latch(status: Option<&IgtStatus>) -> Option<String> {
    let s = status.filter(|s| s.launch_latched)?;
    let reason = s
        .launch_latch_reason
        .as_deref()
        .map(|r| clean(r, 400))
        .unwrap_or_default();
    Some(if reason.is_empty() {
        LATCH_REASON.to_owned()
    } else {
        reason
    })
}

pub(crate) fn current_launch_latch() -> Option<String> {
    launch_latch(IGT_STATUS.read().as_ref())
}

/// The full disabled reason for a Launch control: the latch reason wins over
/// a shorter policy reason, so it is never lost to truncation.
pub(crate) fn launch_reason(policy_reason: Option<&str>, latch: Option<&str>) -> Option<String> {
    match (latch, policy_reason) {
        (Some(latch), Some(policy)) if policy.contains(latch) => Some(policy.to_owned()),
        (Some(latch), _) => Some(latch.to_owned()),
        (None, policy) => policy.map(str::to_owned),
    }
}

// ---------------------------------------------------------------------------
// FC SD card (section 7.5)
// ---------------------------------------------------------------------------

pub(crate) const SD_RETRY: &str = "FcSdRetry";
pub(crate) const SD_NOT_READY: &str = "FC SD card not mounted / not writable";

#[derive(Clone, Debug, PartialEq)]
pub(crate) struct SdView {
    pub warning: bool,
    pub text: String,
}

/// The FC SD state for the Retry SD control.
pub(crate) fn sd_view(status: Option<&IgtStatus>) -> SdView {
    let pending = status.is_some_and(|s| s.sd_retry_pending);
    let (warning, base) = match status.and_then(|s| s.sd_ready) {
        Some(true) => (false, "FC SD card ready"),
        Some(false) => (true, SD_NOT_READY),
        None => (false, "FC SD card: no report yet"),
    };
    let text = if pending {
        format!("{base} · Retry pending")
    } else {
        base.to_owned()
    };
    SdView { warning, text }
}

/// Retry SD is refused while one is still pending on the FC.
pub(crate) fn sd_retry_blocked(status: Option<&IgtStatus>) -> Option<&'static str> {
    status
        .is_some_and(|s| s.sd_retry_pending)
        .then_some("An SD retry is already pending on the FC.")
}

// ---------------------------------------------------------------------------
// Ground-test settings: mock wet dress, HITL replay (sections 7.2, 7.3)
// ---------------------------------------------------------------------------

pub(crate) const SETTINGS_PATH: &str = "/api/igt/settings";

/// `GET /api/igt/settings` (and the PUT reply, when it echoes them).
#[derive(Deserialize, Serialize, Clone, Copy, Debug, PartialEq, Eq, Default)]
pub(crate) struct IgtSettings {
    pub mock_wet_dress: bool,
    pub hitl_replay: bool,
}

/// `PUT /api/igt/settings`: only the field being changed.
#[derive(Serialize, Clone, Copy, Debug, PartialEq, Eq, Default)]
pub(crate) struct SettingsUpdate {
    #[serde(skip_serializing_if = "Option::is_none")]
    pub mock_wet_dress: Option<bool>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub hitl_replay: Option<bool>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Toggle {
    MockWetDress,
    HitlReplay,
}

impl Toggle {
    pub(crate) fn id(self) -> &'static str {
        match self {
            Self::MockWetDress => "mock_wet_dress",
            Self::HitlReplay => "hitl_replay",
        }
    }
    pub(crate) fn label(self) -> &'static str {
        match self {
            Self::MockWetDress => "Mock wet dress (flight fill steps)",
            Self::HitlReplay => "HITL ground-test replay",
        }
    }
    pub(crate) fn help(self) -> &'static str {
        match self {
            Self::MockWetDress => {
                "The ground test runs the flight fill steps (nitrogen fill and the normally-open checks) instead of the test-fire fill sequence."
            }
            Self::HitlReplay => {
                "HITL keeps its own fill side; the FC's SD-card replay is the flight data source, with the Ground test controls and SIMULATED labels."
            }
        }
    }
    /// Whether the station's mode offers this toggle
    /// (`mode_profile.ground_test_settings`).
    pub(crate) fn offered(self, profile: Option<&super::mode_profile::ModeProfile>) -> bool {
        profile.is_some_and(|p| p.offers_setting(self.id()))
    }
    pub(crate) fn value(self, status: Option<&IgtStatus>) -> Option<bool> {
        let s = status?;
        Some(match self {
            Self::MockWetDress => s.mock_wet_dress,
            Self::HitlReplay => s.hitl_replay,
        })
    }
    pub(crate) fn update(self, on: bool) -> SettingsUpdate {
        match self {
            Self::MockWetDress => SettingsUpdate {
                mock_wet_dress: Some(on),
                hitl_replay: None,
            },
            Self::HitlReplay => SettingsUpdate {
                mock_wet_dress: None,
                hitl_replay: Some(on),
            },
        }
    }
    /// The confirm dialog for turning it `on` or off: (title, lines, button).
    pub(crate) fn confirm_copy(
        self,
        on: bool,
    ) -> (&'static str, &'static [&'static str], &'static str) {
        match (self, on) {
            (Self::MockWetDress, true) => (
                "Turn on mock wet dress?",
                &[
                    "The integrated ground test will run the FLIGHT fill steps instead of the test-fire fill sequence: the nitrogen fill step and the normally-open checks.",
                    "It is a station setting: it stays on for every operator, and across restarts, until an administrator turns it off.",
                ],
                "Turn on mock wet dress",
            ),
            (Self::MockWetDress, false) => (
                "Turn off mock wet dress?",
                &["The integrated ground test goes back to the test-fire fill sequence."],
                "Turn off mock wet dress",
            ),
            (Self::HitlReplay, true) => (
                "Turn on the HITL ground-test replay?",
                &[
                    "HITL keeps its own fill rules (HITL GSE path, interlocks and the bench or simulated plant), and the FC's SD-card CSV replay becomes the flight data source.",
                    "The Ground test section, the IGT commands, the SIMULATED banner and labels appear as in Integrated ground test. Launch needs FC IGT Ready, and Advance and Rewind are refused while the FC replays.",
                    "The FC must be running the ground-test image.",
                ],
                "Turn on HITL replay",
            ),
            (Self::HitlReplay, false) => (
                "Turn off the HITL ground-test replay?",
                &[
                    "HITL goes back to its normal flight data; the ground-test controls and SIMULATED labels go away.",
                ],
                "Turn off HITL replay",
            ),
        }
    }
}

/// Why a settings toggle cannot be changed now, or None.
pub(crate) fn toggle_disabled_reason(
    admin: bool,
    connected: bool,
    rrls: bool,
    inhibited: bool,
) -> Option<String> {
    if rrls {
        Some("Ground-test settings are changed at the primary ground station.".into())
    } else if !admin {
        Some("Administrator required.".into())
    } else if inhibited {
        Some("Actions Disabled is on (header toggle).".into())
    } else if !connected {
        Some("Not connected to the ground station.".into())
    } else {
        None
    }
}

/// Fold a settings reply into the shown status.
pub(crate) fn apply_settings(settings: IgtSettings) {
    let Some(mut next) = IGT_STATUS.peek().clone() else {
        return;
    };
    if (next.mock_wet_dress, next.hitl_replay) != (settings.mock_wet_dress, settings.hitl_replay) {
        next.mock_wet_dress = settings.mock_wet_dress;
        next.hitl_replay = settings.hitl_replay;
        *IGT_STATUS.write() = Some(next);
    }
}

// ---------------------------------------------------------------------------
// Prepare / confirm (IgtEnter, IgtLivePyro)
// ---------------------------------------------------------------------------

#[derive(Serialize, Debug, Clone, PartialEq)]
pub(crate) struct PrepareRequest {
    pub action: &'static str,
}

#[derive(Deserialize, Debug, Clone, PartialEq)]
pub(crate) struct Prepared {
    pub ticket: String,
    #[serde(default)]
    pub expires_ms: Option<u64>,
    #[serde(default)]
    pub required_confirmation: Option<String>,
}

#[derive(Serialize, Debug, Clone, PartialEq)]
pub(crate) struct ConfirmRequest {
    pub ticket: String,
    pub confirmation: Option<String>,
}

/// The prepare action for a ticket-only command.
pub(crate) fn prepare_action(cmd: &str) -> Option<&'static str> {
    match cmd {
        ENTER => Some("enter"),
        LIVE_PYRO => Some("live_pyro"),
        THRUST => Some("enter_thrust"),
        _ => None,
    }
}

/// Exactly `LIVE PYRO`: case, spacing and nothing else.
pub(crate) fn live_pyro_phrase_ok(typed: &str) -> bool {
    typed == LIVE_PYRO_PHRASE
}

/// The confirm body for a prepared ticket, or why it cannot be sent. The
/// station's required phrase is never substituted for what was typed.
pub(crate) fn confirm_request(
    prepared: &Prepared,
    typed: Option<&str>,
) -> Result<ConfirmRequest, String> {
    if prepared.ticket.trim().is_empty() {
        return Err("The station returned no ticket.".into());
    }
    let confirmation = match prepared.required_confirmation.as_deref() {
        None => None,
        Some(required) => {
            if typed != Some(required) {
                return Err(format!("Type {required} exactly to confirm."));
            }
            Some(required.to_owned())
        }
    };
    Ok(ConfirmRequest {
        ticket: prepared.ticket.clone(),
        confirmation,
    })
}

/// The station's refusal text from `HTTP nnn: {"message"|"error": ...}`.
pub(crate) fn refusal(error: &str) -> String {
    let body = error.split_once(": ").map_or(error, |(_, body)| body);
    serde_json::from_str::<Value>(body)
        .ok()
        .and_then(|v| {
            v.get("message")
                .and_then(Value::as_str)
                .or_else(|| v.get("error").and_then(Value::as_str))
                .map(str::to_owned)
        })
        .unwrap_or_else(|| error.to_owned())
        .chars()
        .filter(|c| !c.is_control())
        .take(400)
        .collect()
}

/// Why the LIVE PYRO button is disabled, or None.
pub(crate) fn live_pyro_disabled_reason(
    status: Option<&IgtStatus>,
    admin: bool,
    connected: bool,
    rrls: bool,
) -> Option<String> {
    if rrls {
        return Some("LIVE PYRO is armed from the primary ground station.".into());
    }
    if !admin {
        return Some("Administrator required.".into());
    }
    if !connected {
        return Some("Not connected to the ground station.".into());
    }
    let Some(s) = status else {
        return Some("No FC ground-test status yet.".into());
    };
    if !s.supported {
        return Some("The FC has no ground-test support.".into());
    }
    if s.live_pyro {
        return Some("LIVE PYRO is already armed. Use Dry-run to disarm.".into());
    }
    if !s.ready() {
        return Some(format!("FC IGT must be Ready (now {}).", s.mode_label()));
    }
    None
}

/// Why the Enter button is disabled, or None.
pub(crate) fn enter_disabled_reason(
    status: Option<&IgtStatus>,
    permitted: bool,
    connected: bool,
    rrls: bool,
    station_igt: bool,
) -> Option<String> {
    if rrls {
        return Some("Ground test is entered from the primary ground station.".into());
    }
    if !permitted {
        return Some("Not permitted by your account.".into());
    }
    if !connected {
        return Some("Not connected to the ground station.".into());
    }
    if !station_igt {
        return Some("Switch the station to Integrated ground test (Settings > Station), or turn on the HITL ground-test replay in HITL, first.".into());
    }
    match status {
        Some(s) if s.fc_image == "flight" || (s.updated_ms.is_some() && !s.supported) => {
            Some("The FC has no ground-test support (flight image).".into())
        }
        Some(s) if matches!(s.mode(), "validating" | "ready" | "sim") => {
            Some(format!("FC IGT is already {}.", s.mode_label()))
        }
        _ => None,
    }
}

pub(crate) const ENTER_TITLE: &str = "Enter integrated ground test?";
pub(crate) const ENTER_LINES: [&str; 4] = [
    "This is a REAL fill and a REAL motor fire on the stand, with the whole rocket powered as for flight.",
    "After Launch the FC stops using its flight sensors and replays a recorded flight from the CSV files on its SD card. Its real estimator, state machine and deployment logic run on that replayed data.",
    "Pyro outputs start DRY-RUN: drogue and main events are logged, not fired. LIVE PYRO is a separate, typed confirmation.",
    "The FC must be in Startup. It validates the CSVs now; a CSV problem shows as a fault with its file and line.",
];
pub(crate) const THRUST_TITLE: &str = "Enter integrated ground test with the stand's thrust?";
pub(crate) const THRUST_LINES: [&str; 4] = [
    "This is a REAL fill and a REAL motor fire on the stand, with the whole rocket powered as for flight.",
    "The station uploads the vehicle and the predicted thrust curve now. After Launch the FC flies a simulated flight driven by the stand's measured thrust, streamed over the radio a second behind; if the stream falls behind it uses the predicted curve.",
    "Pyro outputs start DRY-RUN: drogue and main events are logged, not fired. Real motion of the vehicle ends the simulation at once.",
    "The FC must be in Startup. Wait for FC IGT Ready (the upload complete) before Launch.",
];
pub(crate) const LIVE_PYRO_TITLE: &str = "Arm LIVE PYRO on the stand?";
pub(crate) const LIVE_PYRO_LINES: [&str; 3] = [
    "The REAL drogue (CO2) and main (REEF) charges WILL FIRE on the stand when the replayed flight reaches apogee and the reefing altitude.",
    "Only arm this with the charges you intend to fire installed, the stand area clear and the recovery hardware restrained.",
    "Dry-run disarms it at any time, including after Launch. Any FC reset or Abort returns the FC to Off.",
];

// ---------------------------------------------------------------------------
// SIMULATED labels
// ---------------------------------------------------------------------------

pub(crate) const SIMULATED: &str = "SIMULATED";

/// "SIMULATED · {text}", unless the text already says so.
pub(crate) fn tag_simulated(text: &str) -> String {
    if text.to_ascii_uppercase().contains(SIMULATED) {
        text.to_owned()
    } else {
        format!("{SIMULATED} · {text}")
    }
}

/// Estimator notice title while the FC runs on replayed input.
pub(crate) fn estimator_title(title: &str, simulated_input: bool) -> String {
    if !simulated_input || title.to_ascii_uppercase().contains(SIMULATED) {
        title.to_owned()
    } else {
        format!("SIMULATED input: {title}")
    }
}

/// Station notifications about a replayed flight ("SIMULATED flight: drogue
/// DRY-RUN (not fired) at 812 m") or a dry-run pulse ("IGT dry-run: ...").
pub(crate) fn is_simulated_message(message: &str) -> bool {
    let upper = message.trim_start().to_ascii_uppercase();
    upper.starts_with(SIMULATED) || upper.starts_with("IGT DRY-RUN")
}

// ---------------------------------------------------------------------------
// Replayed samples (SIM_SAMPLE)
// ---------------------------------------------------------------------------

/// The station's data type for replayed rows (`values = [kind, t, v0..v5]`).
pub(crate) const SIM_SAMPLE: &str = "SIM_SAMPLE";

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum SimKind {
    Imu,
    Baro,
    Gps,
    Ascent,
    Descent,
}

impl SimKind {
    pub(crate) fn from_code(code: f32) -> Option<Self> {
        if !code.is_finite() || code.fract() != 0.0 {
            return None;
        }
        Some(match code as i32 {
            1 => Self::Imu,
            2 => Self::Baro,
            3 => Self::Gps,
            4 => Self::Ascent,
            5 => Self::Descent,
            _ => return None,
        })
    }
    pub(crate) fn label(self) -> &'static str {
        match self {
            Self::Imu => "IMU (SIMULATED)",
            Self::Baro => "Barometer (SIMULATED)",
            Self::Gps => "GPS (SIMULATED)",
            Self::Ascent => "Ascent state (SIMULATED)",
            Self::Descent => "Descent state (SIMULATED)",
        }
    }
    fn from_suffix(suffix: &str) -> Option<Self> {
        Some(match suffix {
            "IMU" | "IMU_DATA" => Self::Imu,
            "BARO" | "BAROMETER" | "BAROMETER_DATA" => Self::Baro,
            "GPS" | "GPS_DATA" | "GPS_NAV" => Self::Gps,
            "ASCENT" | "ASCENT_STATE" => Self::Ascent,
            "DESCENT" | "DESCENT_STATE" => Self::Descent,
            _ => return None,
        })
    }
}

/// A data type that carries replayed data: `SIM_SAMPLE`, or a per-kind split
/// such as `SIM_IMU_DATA` / `SIM_GPS`.
pub(crate) fn is_simulated_type(data_type: &str) -> bool {
    data_type == SIM_SAMPLE
        || data_type
            .strip_prefix("SIM_")
            .is_some_and(|s| SimKind::from_suffix(s).is_some())
}

/// The kind of a replayed row, and the index where its six values start.
pub(crate) fn sim_kind(data_type: &str, values: &[Option<f32>]) -> Option<(SimKind, usize)> {
    if data_type == SIM_SAMPLE {
        let kind = SimKind::from_code(values.first().copied().flatten()?)?;
        return Some((kind, 2));
    }
    let kind = SimKind::from_suffix(data_type.strip_prefix("SIM_")?)?;
    Some((kind, 0))
}

/// A replayed GPS fix (lat, lon) from a replayed row.
pub(crate) fn sim_gps(data_type: &str, values: &[Option<f32>]) -> Option<(f64, f64)> {
    let (SimKind::Gps, start) = sim_kind(data_type, values)? else {
        return None;
    };
    let lat = values.get(start).copied().flatten()? as f64;
    let lon = values.get(start + 1).copied().flatten()? as f64;
    crate::geo_position::valid_lat_lon(lat, lon).then_some((lat, lon))
}

/// A series label for a data type: replayed types say SIMULATED.
pub(crate) fn series_label(data_type: Option<&str>, label: &str) -> String {
    match data_type {
        // A bare per-kind type ("SIM_IMU_DATA") gets the kind's own name.
        Some(t) if label.trim().is_empty() || label == t => {
            match t.strip_prefix("SIM_").and_then(SimKind::from_suffix) {
                Some(kind) => kind.label().to_owned(),
                None if t == SIM_SAMPLE => "Replayed flight (SIMULATED)".to_owned(),
                None => label.to_owned(),
            }
        }
        Some(t) if is_simulated_type(t) && !label.to_ascii_uppercase().contains(SIMULATED) => {
            format!("{label} (SIMULATED)")
        }
        _ => label.to_owned(),
    }
}

/// Mark replayed series in a layout's data tabs (tab and subtab labels).
pub(crate) fn label_simulated_series(layout: &mut super::layout::DataTabLayout) {
    for tab in &mut layout.tabs {
        let tab_simulated = is_simulated_type(&tab.id);
        if tab_simulated {
            tab.label = series_label(Some(&tab.id), &tab.label);
        }
        for sub in tab.subtabs.iter_mut().flatten() {
            let source = sub.data_type.clone().unwrap_or_else(|| tab.id.clone());
            sub.label = series_label(Some(&source), &sub.label);
        }
    }
}

/// The replayed GPS track drawn on the map. Fed from telemetry ingestion
/// (no reactive context there), read by the map on a timer.
pub(crate) mod sim_track {
    use std::sync::Mutex;
    use std::sync::atomic::{AtomicU64, Ordering};

    const MAX_POINTS: usize = 4_000;

    #[derive(Default)]
    struct Track {
        points: Vec<(f64, f64)>,
        last_ms: i64,
        /// None until the station reports; then the FC's "GPS simulated" bit.
        gps_simulated: Option<bool>,
    }
    static TRACK: Mutex<Track> = Mutex::new(Track {
        points: Vec::new(),
        last_ms: i64::MIN,
        gps_simulated: None,
    });
    static REVISION: AtomicU64 = AtomicU64::new(0);

    fn with<R>(f: impl FnOnce(&mut Track) -> R) -> Option<R> {
        TRACK.lock().ok().map(|mut t| f(&mut t))
    }

    pub(crate) fn revision() -> u64 {
        REVISION.load(Ordering::Acquire)
    }
    pub(crate) fn points() -> Vec<(f64, f64)> {
        with(|t| t.points.clone()).unwrap_or_default()
    }
    pub(crate) fn clear() {
        if with(|t| {
            let had = !t.points.is_empty();
            t.points.clear();
            t.last_ms = i64::MIN;
            had
        }) == Some(true)
        {
            REVISION.fetch_add(1, Ordering::AcqRel);
        }
    }
    pub(crate) fn set_gps_simulated(value: Option<bool>) {
        with(|t| t.gps_simulated = value);
    }
    /// Append a replayed fix. It stops when the FC switches GPS back to real.
    pub(crate) fn observe(timestamp_ms: i64, fix: (f64, f64)) {
        let added = with(|t| {
            if t.gps_simulated == Some(false) || timestamp_ms <= t.last_ms {
                return false;
            }
            t.last_ms = timestamp_ms;
            if t.points.last() == Some(&fix) {
                return false;
            }
            if t.points.len() >= MAX_POINTS {
                // Keep the shape: drop every other point of the older half.
                let half = t.points.len() / 2;
                let mut kept: Vec<(f64, f64)> =
                    t.points[..half].iter().step_by(2).copied().collect();
                kept.extend_from_slice(&t.points[half..]);
                t.points = kept;
            }
            t.points.push(fix);
            true
        });
        if added == Some(true) {
            REVISION.fetch_add(1, Ordering::AcqRel);
        }
    }
    #[cfg(test)]
    pub(crate) fn reset_for_test() {
        with(|t| {
            *t = Track {
                points: Vec::new(),
                last_ms: i64::MIN,
                gps_simulated: None,
            }
        });
    }
}

/// Telemetry ingestion hook: replayed GPS rows extend the SIMULATED track.
pub(crate) fn observe_row(row: &super::TelemetryRow) {
    if let Some(fix) = sim_gps(&row.data_type, &row.values) {
        sim_track::observe(row.timestamp_ms, fix);
    }
}

#[cfg(test)]
mod tests;
