//! The live ingest status card (`GET /api/ingest/live/<board>`, the HTFP's
//! today): whether the external board is streaming, its clock skew, pressure
//! role, refused batches and totals, the stream's silences (the current and
//! the last gap, and the backfill that arrived for it), refusals per reason,
//! the station's recorder queue, and which PT the station uses for the
//! tank and chamber pressure and why. The station layout places it: a data
//! subtab's `live_ingest_status` names the board. Polled once a second while
//! the subtab is open and the page is on screen.
use dioxus::prelude::*;
use serde::Deserialize;
use std::collections::BTreeMap;

/// The poll interval.
pub(crate) const POLL_MS: u64 = 1_000;
/// A last batch older than this is stale (the station's "connected" window).
pub(crate) const STALE_MS: i64 = 2_000;
/// Clock skew the station accepts silently (GS time minus the newest sample).
const SKEW_LATE_OK_MS: i64 = 5_000;
const SKEW_FUTURE_OK_MS: i64 = 250;

pub(crate) fn status_path(board: &str) -> String {
    format!("/api/ingest/live/{board}")
}

#[derive(Clone, Debug, Default, Deserialize, PartialEq)]
#[serde(default)]
pub(crate) struct Totals {
    pub accepted: u64,
    pub duplicates: u64,
    pub out_of_range: u64,
    pub tank_psi_missing: u64,
    pub chamber_psi_missing: u64,
    pub kg50_missing: u64,
}

/// A silence of the stream as the station measured it (`last_gap`).
#[derive(Clone, Debug, Default, Deserialize, PartialEq)]
#[serde(default)]
pub(crate) struct Gap {
    pub stream_id: Option<String>,
    pub started_utc_ms: i64,
    pub ended_utc_ms: Option<i64>,
    pub gap_ms: i64,
    /// Samples later resent from inside the silence.
    pub backfilled_samples: u64,
}

/// The station's recorder queue between the ingest and its database.
#[derive(Clone, Debug, Default, Deserialize, PartialEq)]
#[serde(default)]
pub(crate) struct RecorderQueue {
    pub queued: u64,
    pub capacity: u64,
    pub high_water: u64,
}

/// One pressure source choice (`tank_pressure_source` /
/// `chamber_pressure_source`); the other source's health is `valve_board`
/// for the tank and `daq` for the chamber.
#[derive(Clone, Debug, Default, Deserialize, PartialEq)]
#[serde(default)]
pub(crate) struct SourceChoice {
    pub source: String,
    pub reason: String,
    pub htfp: String,
    pub valve_board: Option<String>,
    pub daq: Option<String>,
    pub secondary: Option<String>,
    pub tank_pt_suspect: bool,
    pub chamber_pt_suspect: bool,
    pub fire_t0_utc_ms: Option<i64>,
    pub fire_final: bool,
    pub htfp_present: bool,
    pub valve_board_present: bool,
    pub daq_present: bool,
}

#[derive(Clone, Debug, Default, Deserialize, PartialEq)]
#[serde(default)]
pub(crate) struct LiveIngestStatus {
    pub source: String,
    pub connected: bool,
    pub stream_id: Option<String>,
    pub last_batch_age_ms: Option<i64>,
    pub last_accepted_utc_ms: Option<i64>,
    pub clock_skew_ms: Option<i64>,
    pub pressure_role: String,
    pub tank_pressure_disabled: bool,
    pub kg50_absent: bool,
    pub batches: u64,
    pub refused: u64,
    pub totals: Totals,
    pub tank_pressure_source: Option<SourceChoice>,
    pub chamber_pressure_source: Option<SourceChoice>,
    /// TEMPORARY on the station: the HTFP chamber PT is shown as the DAQ
    /// chamber pressure (the DAQ chamber channel is silent).
    pub chamber_stand_in: bool,
    /// The last batch was simulated data (recorded and charted as
    /// `HTFP_SIM`, never a real test).
    pub simulated: bool,
    /// The silence going on now (over 2 s), in ms.
    pub current_gap_ms: Option<i64>,
    pub last_gap: Option<Gap>,
    /// Refused requests per reply `code`.
    pub refused_by_code: BTreeMap<String, u64>,
    pub recorder_queue: Option<RecorderQueue>,
}

/// `ok`, `warn`, `danger` or `neutral` (the design system's badge and notice
/// tones).
pub(crate) type Tone = &'static str;

/// The stream's state in one word.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Link {
    NeverConnected,
    Streaming,
    Stale,
}

impl Link {
    pub(crate) fn of(status: &LiveIngestStatus) -> Self {
        match status.last_batch_age_ms {
            None => Self::NeverConnected,
            Some(age) if status.connected && age <= STALE_MS => Self::Streaming,
            Some(_) => Self::Stale,
        }
    }
    fn badge(self) -> (&'static str, Tone) {
        match self {
            Self::NeverConnected => ("Never connected", "neutral"),
            Self::Streaming => ("Streaming", "ok"),
            Self::Stale => ("Stale", "warn"),
        }
    }
}

/// One row of the card: label, value and tone.
#[derive(Clone, Debug, PartialEq)]
pub(crate) struct Row {
    pub label: &'static str,
    pub value: String,
    pub tone: Tone,
}

fn row(label: &'static str, value: impl Into<String>, tone: Tone) -> Row {
    Row {
        label,
        value: value.into(),
        tone,
    }
}

/// "0.4 s", "12 s", "3 min", "2 h".
pub(crate) fn age_label(ms: i64) -> String {
    let ms = ms.max(0);
    if ms < 10_000 {
        format!("{:.1} s", ms as f64 / 1000.0)
    } else if ms < 120_000 {
        format!("{} s", ms / 1000)
    } else if ms < 2 * 3_600_000 {
        format!("{} min", ms / 60_000)
    } else {
        format!("{} h", ms / 3_600_000)
    }
}

fn skew_row(skew: Option<i64>) -> Row {
    match skew {
        None => row("Clock skew", "no sample yet", "neutral"),
        Some(ms) => {
            let tone = if ms > SKEW_LATE_OK_MS || ms < -SKEW_FUTURE_OK_MS {
                "warn"
            } else {
                "neutral"
            };
            let side = if ms > 0 {
                " (samples late)"
            } else if ms < 0 {
                " (samples ahead of GS time)"
            } else {
                ""
            };
            row("Clock skew", format!("{ms:+} ms{side}"), tone)
        }
    }
}

fn role_label(role: &str) -> String {
    match role {
        "ox_tank" => "ox tank PT (tank_psi)".into(),
        "chamber" => "chamber PT (chamber_psi)".into(),
        "off" => "off (no pressure)".into(),
        other => other.to_string(),
    }
}

fn source_label(source: &str) -> &str {
    match source {
        "valve_board" => "Valve Board PT",
        "daq" => "DAQ chamber PT",
        "htfp" => "HTFP PT",
        "none" | "" => "none",
        other => other,
    }
}

fn choice_row(label: &'static str, choice: Option<&SourceChoice>, suspect: bool) -> Row {
    let Some(choice) = choice else {
        return row(label, "not reported", "neutral");
    };
    let mut value = source_label(&choice.source).to_string();
    if !choice.reason.is_empty() {
        value.push_str(": ");
        value.push_str(&choice.reason);
    }
    if choice.fire_final
        && let Some(t0) = choice.fire_t0_utc_ms
    {
        value.push_str(&format!(
            " (recorded for the fire at T0 {})",
            crate::telemetry_dashboard::recording_store_view::utc_label(t0)
        ));
    }
    let tone = if choice.source == "none" || choice.source.is_empty() || suspect {
        "warn"
    } else {
        "neutral"
    };
    row(label, value, tone)
}

/// "busy 3, clock_skew 1" (largest first), or None without refusals.
fn refusal_reasons(by_code: &BTreeMap<String, u64>) -> Option<String> {
    let mut codes: Vec<_> = by_code.iter().filter(|(_, n)| **n > 0).collect();
    codes.sort_by(|a, b| b.1.cmp(a.1).then(a.0.cmp(b.0)));
    (!codes.is_empty()).then(|| {
        codes
            .iter()
            .map(|(code, n)| format!("{code} {n}"))
            .collect::<Vec<_>>()
            .join(", ")
    })
}

fn gap_rows(status: &LiveIngestStatus) -> Vec<Row> {
    let mut rows = Vec::new();
    if let Some(ms) = status.current_gap_ms {
        rows.push(row(
            "Current gap",
            format!("nothing received for {}", age_label(ms)),
            "warn",
        ));
    }
    rows.push(match &status.last_gap {
        None => row("Last gap", "none", "neutral"),
        Some(gap) => {
            let backfill = if gap.backfilled_samples > 0 {
                format!("{} samples backfilled", gap.backfilled_samples)
            } else {
                "nothing backfilled".into()
            };
            row(
                "Last gap",
                format!(
                    "{} from {} ({backfill})",
                    age_label(gap.gap_ms),
                    crate::telemetry_dashboard::recording_store_view::utc_label(gap.started_utc_ms)
                ),
                if gap.backfilled_samples > 0 {
                    "neutral"
                } else {
                    "warn"
                },
            )
        }
    });
    if let Some(q) = status.recorder_queue.as_ref().filter(|q| q.capacity > 0) {
        rows.push(row(
            "Recorder queue",
            format!(
                "{} of {} rows waiting (peak {})",
                q.queued, q.capacity, q.high_water
            ),
            if q.queued * 2 > q.capacity {
                "warn"
            } else {
                "neutral"
            },
        ));
    }
    rows
}

/// The card's content: the headline badge, an optional notice and the rows.
#[derive(Clone, Debug, PartialEq)]
pub(crate) struct CardView {
    pub badge: &'static str,
    pub tone: Tone,
    pub notices: Vec<(String, Tone)>,
    pub rows: Vec<Row>,
}

pub(crate) fn card_view(board: &str, status: &LiveIngestStatus) -> CardView {
    let link = Link::of(status);
    let (mut badge, mut tone) = link.badge();
    let mut notices = Vec::new();
    if status.simulated {
        if link == Link::Streaming {
            (badge, tone) = ("SIMULATED", "danger");
        }
        notices.push((
            format!(
                "SIMULATED data: the {board} stream is a simulation, not a real test. It is recorded and charted apart (sender {board}_SIM) and never used as real data."
            ),
            "danger",
        ));
    }
    match link {
        Link::NeverConnected => notices.push((
            format!("No {board} batch since the station started."),
            "neutral",
        )),
        Link::Stale => notices.push((
            format!(
                "No {board} batch for {}: the stream stopped.",
                age_label(status.last_batch_age_ms.unwrap_or_default())
            ),
            "warn",
        )),
        Link::Streaming => {}
    }
    if let Some(ms) = status.current_gap_ms
        && link == Link::Streaming
    {
        notices.push((format!("No {board} request for {}.", age_label(ms)), "warn"));
    }
    if status.refused > 0 {
        notices.push((
            match refusal_reasons(&status.refused_by_code) {
                Some(reasons) => format!(
                    "{} batch(es) refused by the station ({reasons}).",
                    status.refused
                ),
                None => format!(
                    "{} batch(es) refused by the station (clock skew, invalid or contradicting batches, rate limit).",
                    status.refused
                ),
            },
            "warn",
        ));
    }
    if status.chamber_stand_in {
        notices.push((
            format!(
                "Temporary stand-in: the {board} chamber PT is shown as the DAQ chamber pressure (the DAQ chamber channel is silent)."
            ),
            "warn",
        ));
    }
    let tank = status.tank_pressure_source.as_ref();
    let chamber = status.chamber_pressure_source.as_ref();
    let t = &status.totals;
    let missing = [
        (t.tank_psi_missing, "tank psi"),
        (t.chamber_psi_missing, "chamber psi"),
        (t.kg50_missing, "50 kg"),
    ]
    .iter()
    .filter(|(n, _)| *n > 0)
    .map(|(n, what)| format!("{n} {what}"))
    .collect::<Vec<_>>();
    let mut rows = vec![
        row(
            "Last batch",
            status
                .last_batch_age_ms
                .map(|age| format!("{} ago", age_label(age)))
                .unwrap_or_else(|| "never".into()),
            if link == Link::Stale {
                "warn"
            } else {
                "neutral"
            },
        ),
        skew_row(status.clock_skew_ms),
        row(
            "Pressure role",
            role_label(&status.pressure_role),
            "neutral",
        ),
        row(
            "50 kg cell",
            if status.kg50_absent {
                "absent (load is the 1000 kg cell alone)"
            } else {
                "present"
            },
            "neutral",
        ),
        row(
            "Batches",
            format!(
                "{} accepted batch(es), {} refused",
                status.batches, status.refused
            ),
            if status.refused > 0 {
                "warn"
            } else {
                "neutral"
            },
        ),
        row(
            "Samples",
            format!(
                "{} accepted, {} duplicate, {} out of range",
                t.accepted, t.duplicates, t.out_of_range
            ),
            if t.out_of_range > 0 {
                "warn"
            } else {
                "neutral"
            },
        ),
        row(
            "Missing",
            if missing.is_empty() {
                "none".to_string()
            } else {
                missing.join(", ")
            },
            if missing.is_empty() {
                "neutral"
            } else {
                "warn"
            },
        ),
        choice_row(
            "Tank pressure",
            tank,
            tank.is_some_and(|c| c.tank_pt_suspect),
        ),
        {
            let mut chamber_row = choice_row(
                "Chamber pressure",
                chamber,
                chamber.is_some_and(|c| c.chamber_pt_suspect),
            );
            if status.chamber_stand_in {
                chamber_row
                    .value
                    .push_str(" · shown as the DAQ chamber pressure (temporary stand-in)");
                chamber_row.tone = "warn";
            }
            chamber_row
        },
        row(
            "Stream (boot)",
            status
                .stream_id
                .clone()
                .unwrap_or_else(|| "none yet".into()),
            "neutral",
        ),
    ];
    rows.splice(1..1, gap_rows(status));
    if let Some(reasons) = refusal_reasons(&status.refused_by_code) {
        rows.push(row("Refusals", reasons, "warn"));
    }
    CardView {
        badge,
        tone,
        notices,
        rows,
    }
}

fn badge_class(tone: Tone) -> &'static str {
    match tone {
        "ok" => "gs-badge gs-badge--ok",
        "warn" => "gs-badge gs-badge--warn",
        "danger" => "gs-badge gs-badge--danger",
        _ => "gs-badge",
    }
}

fn notice_class(tone: Tone) -> &'static str {
    match tone {
        "warn" => "gs-notice gs-notice--warn",
        "danger" => "gs-notice gs-notice--danger",
        _ => "gs-notice",
    }
}

const CSS: &str = r#"
.gs26-ingest-status{margin:0 0 12px;gap:10px}
.gs26-ingest-status dl{display:grid;grid-template-columns:minmax(110px,max-content) minmax(0,1fr);gap:6px 14px;margin:0;font:500 var(--gs-text-sm)/1.4 var(--gs-font)}
.gs26-ingest-status .gs26-ingest-row{display:contents}
.gs26-ingest-status dt{color:var(--gs-text-muted);font-weight:600}
.gs26-ingest-status dd{margin:0;min-width:0;overflow-wrap:anywhere}
.gs26-ingest-status dd[data-tone=warn]{color:var(--gs-warn-text)}
@media (max-width:520px){.gs26-ingest-status dl{grid-template-columns:minmax(0,1fr)}.gs26-ingest-status dd{margin-bottom:4px}}
"#;

/// The status card for `board`'s live ingest.
#[component]
pub(crate) fn LiveIngestStatusCard(board: String) -> Element {
    let authority = super::neutral_request_owner::use_factory();
    let mut status = use_signal(|| None::<LiveIngestStatus>);
    let mut error = use_signal(|| None::<String>);
    let path = status_path(&board);
    use_future(move || {
        let path = path.clone();
        authority.run(async move {
            loop {
                if crate::telemetry_dashboard::dashboard_page_visible() {
                    match authority.get::<LiveIngestStatus>(&path).await {
                        Ok(next) => {
                            error.set(None);
                            if status.peek().as_ref() != Some(&next) {
                                status.set(Some(next));
                            }
                        }
                        Err(e) => error.set(Some(e)),
                    }
                }
                crate::telemetry_dashboard::sleep_ms(POLL_MS).await;
            }
        })
    });
    let current = status.read().clone();
    let failure = error.read().clone();
    let view = current.as_ref().map(|s| card_view(&board, s));
    let (badge, tone) = match (&view, &failure) {
        (_, Some(_)) => ("Unavailable", "warn"),
        (Some(v), None) => (v.badge, v.tone),
        (None, None) => ("Loading", "neutral"),
    };
    rsx! {
        style {{CSS}}
        section { class: "gs-card gs26-ingest-status", "data-live-ingest-status": "{board}", "data-link": "{badge}", "aria-label": "{board} stream status",
            div { class: "gs-section-header",
                h3 { "{board} stream" }
                span { class: badge_class(tone), "{badge}" }
            }
            if let Some(e) = failure {
                p { class: notice_class("warn"), role: "status", "Stream status unavailable: {e}" }
            }
            if let Some(view) = view {
                for (i, (text, tone)) in view.notices.iter().enumerate() {
                    p { key: "{i}", class: notice_class(tone), role: "status", "data-notice-tone": "{tone}", "{text}" }
                }
                dl {
                    for (r_key, r) in crate::telemetry_dashboard::list_keys::keyed(view.rows.iter(), |r| r.label.to_string()) {
                        div { key: "{r_key}", class: "gs26-ingest-row",
                            dt { "{r.label}" }
                            dd { "data-tone": "{r.tone}", "data-row": "{r.label}", "{r.value}" }
                        }
                    }
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn fixture() -> LiveIngestStatus {
        crate::backend_contract::decode("integration/htfp-live-status")
    }

    #[test]
    fn the_station_status_fixture_decodes_into_the_card() {
        let status = fixture();
        assert_eq!(status.source, "HTFP");
        assert!(status.connected);
        assert_eq!(status.stream_id.as_deref(), Some("htfp-boot-3f2a"));
        assert_eq!(status.pressure_role, "ox_tank");
        assert_eq!(status.refused, 1);
        assert_eq!(status.totals.accepted, 5);
        assert_eq!(status.totals.tank_psi_missing, 1);
        let tank = status.tank_pressure_source.as_ref().unwrap();
        assert_eq!(tank.source, "htfp");
        assert_eq!(tank.valve_board.as_deref(), Some("absent"));
        let chamber = status.chamber_pressure_source.as_ref().unwrap();
        assert_eq!(chamber.source, "none");
        assert_eq!(chamber.daq.as_deref(), Some("absent"));
        assert_eq!(chamber.htfp, "disabled_at_source");
        assert!(!status.chamber_stand_in);
        let view = card_view("HTFP", &status);
        assert_eq!((view.badge, view.tone), ("Streaming", "ok"));
        assert!(
            view.notices
                .iter()
                .any(|(text, tone)| text.contains("1 batch(es) refused") && *tone == "warn")
        );
        let tank_row = view
            .rows
            .iter()
            .find(|r| r.label == "Tank pressure")
            .unwrap();
        assert_eq!(tank_row.value, "HTFP PT: fixture-reason");
        let chamber_row = view
            .rows
            .iter()
            .find(|r| r.label == "Chamber pressure")
            .unwrap();
        assert_eq!(chamber_row.tone, "warn", "no chamber source");
    }

    #[test]
    fn never_connected_stale_and_stand_in_are_told_apart() {
        let never = LiveIngestStatus {
            source: "HTFP".into(),
            pressure_role: "ox_tank".into(),
            ..Default::default()
        };
        let view = card_view("HTFP", &never);
        assert_eq!((view.badge, view.tone), ("Never connected", "neutral"));
        assert_eq!(view.rows[0].value, "never");
        let stale = LiveIngestStatus {
            connected: false,
            last_batch_age_ms: Some(12_400),
            ..fixture()
        };
        let view = card_view("HTFP", &stale);
        assert_eq!((view.badge, view.tone), ("Stale", "warn"));
        assert!(view.notices[0].0.contains("12 s"));
        // Connected on the station but older than 2 s by this poll: stale.
        let late = LiveIngestStatus {
            last_batch_age_ms: Some(2_001),
            ..fixture()
        };
        assert_eq!(Link::of(&late), Link::Stale);
        let mut stand_in = fixture();
        stand_in.chamber_stand_in = true;
        let view = card_view("HTFP", &stand_in);
        assert!(
            view.notices
                .iter()
                .any(|(t, _)| t.contains("Temporary stand-in"))
        );
        let chamber = view
            .rows
            .iter()
            .find(|r| r.label == "Chamber pressure")
            .unwrap();
        assert!(chamber.value.contains("temporary stand-in"));
    }

    #[test]
    fn gaps_refusal_reasons_and_the_recorder_queue_are_shown() {
        let status = fixture();
        let view = card_view("HTFP", &status);
        let last_gap = view.rows.iter().find(|r| r.label == "Last gap").unwrap();
        assert_eq!(last_gap.value, "none");
        assert!(view.rows.iter().all(|r| r.label != "Current gap"));
        let queue = view
            .rows
            .iter()
            .find(|r| r.label == "Recorder queue")
            .unwrap();
        assert!(
            queue.value.contains("of 65536 rows waiting"),
            "{}",
            queue.value
        );
        let gapped = LiveIngestStatus {
            current_gap_ms: Some(21_400),
            last_gap: Some(Gap {
                stream_id: Some("htfp-1".into()),
                started_utc_ms: 1_796_701_640_000,
                ended_utc_ms: Some(1_796_701_738_000),
                gap_ms: 98_000,
                backfilled_samples: 0,
            }),
            refused_by_code: BTreeMap::from([
                ("busy".to_string(), 30),
                ("clock_skew".to_string(), 2),
            ]),
            refused: 32,
            recorder_queue: Some(RecorderQueue {
                queued: 40_000,
                capacity: 65_536,
                high_water: 50_000,
            }),
            ..fixture()
        };
        let view = card_view("HTFP", &gapped);
        let current = view.rows.iter().find(|r| r.label == "Current gap").unwrap();
        assert_eq!(
            (current.value.as_str(), current.tone),
            ("nothing received for 21 s", "warn")
        );
        let last = view.rows.iter().find(|r| r.label == "Last gap").unwrap();
        assert!(last.value.starts_with("98 s from "), "{}", last.value);
        assert!(last.value.ends_with("(nothing backfilled)"));
        assert_eq!(last.tone, "warn");
        let refusals = view.rows.iter().find(|r| r.label == "Refusals").unwrap();
        assert_eq!(refusals.value, "busy 30, clock_skew 2");
        assert!(
            view.notices
                .iter()
                .any(|(t, _)| t == "32 batch(es) refused by the station (busy 30, clock_skew 2).")
        );
        let queue = view
            .rows
            .iter()
            .find(|r| r.label == "Recorder queue")
            .unwrap();
        assert_eq!(queue.tone, "warn");
        let filled = LiveIngestStatus {
            last_gap: Some(Gap {
                backfilled_samples: 28_000,
                gap_ms: 98_000,
                ..Gap::default()
            }),
            ..fixture()
        };
        let view = card_view("HTFP", &filled);
        let last = view.rows.iter().find(|r| r.label == "Last gap").unwrap();
        assert!(last.value.ends_with("(28000 samples backfilled)"));
        assert_eq!(last.tone, "neutral");
    }

    #[test]
    fn simulated_data_is_marked_on_the_card() {
        let real = card_view("HTFP", &fixture());
        assert!(real.notices.iter().all(|(t, _)| !t.contains("SIMULATED")));
        let sim = LiveIngestStatus {
            simulated: true,
            ..fixture()
        };
        let view = card_view("HTFP", &sim);
        assert_eq!((view.badge, view.tone), ("SIMULATED", "danger"));
        assert_eq!(view.notices[0].1, "danger");
        assert!(view.notices[0].0.starts_with("SIMULATED data"));
        assert!(view.notices[0].0.contains("HTFP_SIM"));
    }

    #[test]
    fn skew_and_ages_read_plainly() {
        assert_eq!(age_label(400), "0.4 s");
        assert_eq!(age_label(45_000), "45 s");
        assert_eq!(age_label(600_000), "10 min");
        assert_eq!(skew_row(Some(12)).tone, "neutral");
        assert_eq!(skew_row(Some(6_000)).tone, "warn");
        assert_eq!(skew_row(Some(-300)).tone, "warn");
        assert!(skew_row(Some(-300)).value.contains("ahead"));
    }
}
