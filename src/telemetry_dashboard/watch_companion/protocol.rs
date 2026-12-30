//! Phone ⇄ watch wire format (version 1). See docs/watch-companion.md.
//! The phone renders values to text so watch apps stay generic; ages are
//! relative to the send instant so watches never compare clocks.
use super::registry;
use super::settings::WatchSettings;
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;

pub const PROTOCOL_VERSION: u32 = 1;
/// Largest message either side will accept (WatchConnectivity and the Wear
/// Data Layer both allow far more; this keeps radio time short).
pub const MAX_MESSAGE_BYTES: usize = 32 * 1024;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Mode {
    /// Connected to a real GroundStation or RRLS.
    Live,
    /// Phone is showing the offline preview; every value is example data.
    Demo,
    /// Phone app is running but not connected to any station.
    NoStation,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Level {
    Normal,
    Warn,
    Alert,
    Unknown,
}

#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct Station {
    pub name: String,
    /// `primary` (GroundStation), `rrls`, or `unknown`.
    pub role: String,
    /// `connected`, `connecting` (first connection in progress),
    /// `reconnecting`, `sign_in` (the station needs a login on the phone) or
    /// `offline`.
    pub link: &'static str,
    /// Host (and port) of the station the phone uses; empty when none is
    /// chosen.
    pub address: String,
    /// `scheme://host[:port]` of that station (no credentials, no path);
    /// empty when none is chosen. A watch without a provisioned direct link
    /// fetches its map tiles there (tiles need no login; docs/watch-companion.md
    /// "Tile paths").
    pub base: String,
    /// Lower-case hex SHA-256 of that station's HTTPS leaf certificate
    /// (DER), sent only when the phone itself skips TLS verification for the
    /// station and has read its certificate: the watch then accepts exactly
    /// that certificate, for that host only (`station_trust.rs`,
    /// docs/watch-companion.md "Station trust"). Empty otherwise.
    pub tls_sha256: String,
    /// The phone skips TLS verification for this station and no fingerprint
    /// is known yet: the watch may skip it for this host only.
    pub skip_tls: bool,
    pub telemetry_age_ms: Option<i64>,
}

#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct Clock {
    /// `idle`, `tminus`, or `tplus`.
    pub kind: &'static str,
    /// Remaining (tminus) or elapsed (tplus) milliseconds at send time; for
    /// `idle` the countdown length the next Launch runs (0: not known).
    pub ms: i64,
}

#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct ItemValue {
    pub label: &'static str,
    pub text: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub value: Option<f64>,
    pub unit: &'static str,
    pub age_ms: Option<i64>,
    pub stale: bool,
    pub level: Level,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub clock: Option<Clock>,
}

/// The phone's own location, relayed for the watch's compass map while the
/// watch has no GPS fix of its own (the watch labels it "Phone GPS").
#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct PhoneFix {
    pub lat: f64,
    pub lon: f64,
    /// How old the fix was when the snapshot was built.
    pub age_ms: i64,
}

#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct DemoOffset {
    pub north_m: f64,
    pub east_m: f64,
}

#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct Target {
    pub id: &'static str,
    pub label: String,
    pub lat: f64,
    pub lon: f64,
    pub alt_m: Option<f64>,
    pub age_ms: i64,
    pub stale: bool,
    pub source: String,
    /// Saved/manual position rather than a live GPS fix.
    pub fallback: bool,
    /// Model estimate, not a fix: the station's loss-of-signal prediction
    /// (`rocket_predicted`). Never stale by age; the age is the time since
    /// the last real fix.
    pub predicted: bool,
    /// Demo only: place the target relative to the watch's own position.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub demo_offset: Option<DemoOffset>,
    /// The live rocket's heading (compass degrees) for its arrow: the
    /// station's vehicle attitude, else a GPS course (GroundStation
    /// `watch.rs`, the same keys); absent without either.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub heading_deg: Option<f64>,
    /// `attitude` or `gps_course`.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub heading_source: Option<&'static str>,
}

#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct Page {
    pub id: &'static str,
    pub kind: &'static str,
    pub title: &'static str,
    /// Rows of an `items` page, in the user's order.
    pub items: Vec<String>,
    /// Action buttons: at most two opt-in buttons on an ordinary page and
    /// the highlighted ones (at most six) on the dashboard, both filtered to
    /// what the GS lets this account send on the watch; on the Actions page
    /// every watch action of the station (grouped by section) that the user
    /// has not hidden, the ones the account cannot send marked
    /// `unavailable`.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub actions: Vec<PageAction>,
}

#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct PageAction {
    pub cmd: String,
    pub label: String,
    /// Abort: never disabled on the watch, and its Confirm needs no wait.
    pub abort: bool,
    /// Actions-tab section label ("Fill system"), as the station serves it
    /// (`section_label`, else the mode profile's `section_labels`).
    #[serde(skip_serializing_if = "Option::is_none")]
    pub section: Option<String>,
    /// The button's colour role, already resolved (the station's role, else
    /// its command's, else its section's; `actions::tile_style`): a key of the shared table
    /// `watch/action-roles.json`, which both watches carry. An older watch
    /// ignores it; a newer watch without it (an older phone) uses `neutral`,
    /// `danger` for Abort.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub role: Option<String>,
    /// Confirmation text the watch shows in the confirm step: the station
    /// layout's, else the phone's own copy for the commands it confirms.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub confirm: Option<crate::telemetry_dashboard::layout::ActionConfirm>,
    /// Shown but not sendable from this account (not signed in, no
    /// permission), with the short reason the button shows. The watch
    /// disables such a button. On Abort only while the account's list is
    /// still loading: the watch keeps it pressable and a press says "ABORT
    /// not sent: (reason)"; an Abort the account may not send is not sent to
    /// the watch at all (`actions::with_layout`).
    #[serde(skip_serializing_if = "Option::is_none")]
    pub unavailable: Option<String>,
}

impl PageAction {
    pub fn from_catalog(a: &super::actions::CatalogAction) -> Self {
        let confirm = a.confirm.clone().or_else(|| {
            crate::telemetry_dashboard::command_confirmation::copy(&a.cmd).map(
                |(title, message, button)| crate::telemetry_dashboard::layout::ActionConfirm {
                    title: title.into(),
                    message: message.into(),
                    button: button.into(),
                },
            )
        });
        Self {
            cmd: a.cmd.clone(),
            label: a.label.clone(),
            abort: a.cmd == "Abort",
            section: Some(a.section_title()),
            role: Some(
                crate::telemetry_dashboard::tile_style::resolve_role(
                    a.role.as_deref(),
                    &a.cmd,
                    Some(a.action_section()),
                )
                .to_owned(),
            ),
            confirm,
            unavailable: a.unavailable.clone(),
        }
    }
}

/// The GS's enable state for one page action, and how its button shows it
/// (the Actions tab's rule, `actions::tile_style::tile_state`).
#[derive(Clone, Debug, Default, PartialEq, Serialize)]
pub struct ActionState {
    pub enabled: bool,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub reason: Option<String>,
    /// Lit: the output is confirmed on/open, or its sequence runs, paused or
    /// completed. Absent when not (and from an older phone).
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    pub active: bool,
    /// The badge the Actions tab shows on this button ("Complete",
    /// "Unconfirmed", "Disabled", ...), absent when it shows none.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub badge: Option<String>,
    /// The output's state, which sets the tile's brightness
    /// (`tile_style::OutputState`): `open`, `closed` or `unknown`; absent
    /// for a plain command (and from an older phone: the watch then lights
    /// `active` and shows the rest plain).
    #[serde(skip_serializing_if = "Option::is_none")]
    pub output: Option<&'static str>,
}

#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct CatalogItem {
    pub id: &'static str,
    pub label: &'static str,
    pub group: &'static str,
}

#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct CatalogTarget {
    pub id: &'static str,
    pub label: &'static str,
}

#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct Catalog {
    pub items: Vec<CatalogItem>,
    pub pages: Vec<Page>,
    pub targets: Vec<CatalogTarget>,
}

#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct Account {
    pub signed_in: bool,
    /// `synced`, `pending`, `local_only`, or `error`.
    pub sync: &'static str,
}

#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct Snapshot {
    pub v: u32,
    pub seq: u64,
    pub mode: Mode,
    pub station: Station,
    pub account: Account,
    pub items: BTreeMap<&'static str, ItemValue>,
    pub pages: Vec<Page>,
    pub targets: Vec<Target>,
    pub settings: WatchSettings,
    pub catalog: Catalog,
    /// Enable state of every action on `pages`, from the phone's action
    /// policy. Absent when no page has actions.
    #[serde(skip_serializing_if = "BTreeMap::is_empty")]
    pub actions: BTreeMap<String, ActionState>,
    /// Seconds after which the watch should treat the phone link as lost.
    pub link_timeout_s: u64,
    /// The phone's location (its GPS, not a manual position), absent
    /// without a recent one.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub phone_fix: Option<PhoneFix>,
    /// The station's motor prediction numbers (GroundStation26
    /// `motor_prediction.summary`), absent without them.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub motor: Option<serde_json::Value>,
}

fn shorten(text: &mut String, max_chars: usize) {
    if text.chars().count() > max_chars {
        *text = text
            .chars()
            .take(max_chars.saturating_sub(1))
            .collect::<String>()
            + "…";
    }
}

impl Snapshot {
    /// A smaller copy for a station with very many watch actions, used
    /// only when the full snapshot exceeds [`MAX_MESSAGE_BYTES`]: the
    /// catalog's copy of the Actions page goes (the watch editor then adds
    /// from the published page), and confirmation messages and disabled
    /// reasons are shortened. Commands, labels and confirm titles stay.
    pub fn slimmed(mut self) -> Self {
        for page in self
            .catalog
            .pages
            .iter_mut()
            .filter(|p| p.kind == "actions")
        {
            page.actions.clear();
        }
        for action in self.pages.iter_mut().flat_map(|p| p.actions.iter_mut()) {
            if let Some(confirm) = action.confirm.as_mut() {
                shorten(&mut confirm.message, 100);
            }
        }
        for state in self.actions.values_mut() {
            if let Some(reason) = state.reason.as_mut() {
                shorten(reason, 60);
            }
        }
        self
    }

    /// The last resort when even [`Snapshot::slimmed`] exceeds
    /// [`MAX_MESSAGE_BYTES`] (every watch action of a large station, each
    /// with an output state, badge and disabled reason: about 35 KB):
    /// confirmation messages go (the watch's confirm step keeps the title
    /// and button) and disabled reasons are cut to 30 characters. Commands,
    /// labels, roles, enable and output states stay.
    pub fn slimmed_further(self) -> Self {
        let mut s = self.slimmed();
        for action in s.pages.iter_mut().flat_map(|p| p.actions.iter_mut()) {
            if let Some(confirm) = action.confirm.as_mut() {
                confirm.message.clear();
            }
        }
        for state in s.actions.values_mut() {
            if let Some(reason) = state.reason.as_mut() {
                shorten(reason, 30);
            }
        }
        s
    }
}

/// Every page with its default content. The dashboard carries the
/// station's default highlights and the Actions page every watch action,
/// hidden ones included (without confirmation text, which travels on the
/// published pages): the watch's layout editor and its "Actions on the
/// watch" list choose from these. The Actions page is always there.
pub fn catalog(actions: &super::actions::ActionCatalog) -> Catalog {
    let mut pages: Vec<Page> = registry::PAGES.iter().map(page).collect();
    for p in &mut pages {
        match p.kind {
            "dashboard" => {
                p.items = dashboard_default_items(actions);
                p.actions = super::actions::permitted(
                    &actions.dashboard.actions,
                    &actions.actions,
                    super::settings::MAX_DASHBOARD_ACTIONS,
                )
                .into_iter()
                .map(PageAction::from_catalog)
                .collect();
            }
            "actions" => {
                p.actions = actions
                    .actions
                    .iter()
                    .filter(|a| super::actions::allowed_class(a))
                    .map(|a| PageAction {
                        confirm: None,
                        ..PageAction::from_catalog(a)
                    })
                    .collect();
            }
            _ => {}
        }
    }
    Catalog {
        items: registry::ITEMS
            .iter()
            .map(|i| CatalogItem {
                id: i.id,
                label: i.label,
                group: i.group,
            })
            .collect(),
        pages,
        targets: registry::TARGETS
            .iter()
            .map(|(id, label)| CatalogTarget { id, label })
            .collect(),
    }
}

pub fn page(p: &'static registry::PageDef) -> Page {
    Page {
        id: p.id,
        kind: p.kind.wire(),
        title: p.title,
        items: p.items.iter().map(|i| (*i).to_string()).collect(),
        actions: Vec::new(),
    }
}

fn dashboard_default_items(actions: &super::actions::ActionCatalog) -> Vec<String> {
    let mut out: Vec<String> = Vec::new();
    for id in &actions.dashboard.items {
        if registry::item(id).is_some()
            && !out.contains(id)
            && out.len() < super::settings::MAX_PAGE_ITEMS
        {
            out.push(id.clone());
        }
    }
    out
}

/// Enabled pages in the user's order with their configured rows and the
/// actions that `catalog` (the GS's watch action list for this account)
/// offers: the configured ones (at most two) on ordinary pages; on the
/// dashboard the user's highlights, or the station's defaults while the
/// user has none; on the Actions page all of them but the ones the user
/// hid (`hidden_actions`), in the catalog's order (`ActionCatalog::arranged`),
/// including the ones marked `unavailable`. The Actions page is shown
/// whenever it is enabled, also with no action to show yet.
pub fn resolved_pages(
    settings: &WatchSettings,
    catalog: &super::actions::ActionCatalog,
) -> Vec<Page> {
    use registry::PageKind;
    settings
        .pages
        .iter()
        .filter(|s| s.enabled)
        .filter_map(|s| {
            let def = registry::page(&s.id)?;
            let mut out = page(def);
            let max = super::settings::max_page_actions(def.kind);
            let chosen: Vec<&super::actions::CatalogAction> = match def.kind {
                PageKind::Items => {
                    if !s.items.is_empty() {
                        out.items = s.items.clone();
                    }
                    super::actions::permitted(&s.actions, &catalog.actions, max)
                }
                PageKind::Dashboard => {
                    out.items = if s.items.is_empty() {
                        dashboard_default_items(catalog)
                    } else {
                        s.items.clone()
                    };
                    let wanted = if s.actions.is_empty() {
                        &catalog.dashboard.actions
                    } else {
                        &s.actions
                    };
                    super::actions::permitted(wanted, &catalog.actions, max)
                }
                PageKind::Actions => catalog
                    .actions
                    .iter()
                    .filter(|a| super::actions::allowed_class(a) && !settings.action_hidden(&a.cmd))
                    .take(super::actions::MAX_TOKEN_COMMANDS)
                    .collect(),
                _ => super::actions::permitted(&s.actions, &catalog.actions, max),
            };
            out.actions = chosen.into_iter().map(PageAction::from_catalog).collect();
            Some(out)
        })
        .collect()
}

/// Messages the watch may send. Anything else is ignored. There is no
/// variant that can reach a station command path.
#[derive(Clone, Debug, PartialEq, Deserialize)]
#[serde(tag = "type", rename_all = "snake_case")]
pub enum WatchMessage {
    /// Ask for a full snapshot now (watch app opened). Carries the watch
    /// app's version (absent from builds before it was added).
    Hello {
        #[serde(default)]
        app: Option<super::watch_app::WatchApp>,
        /// The watch holds a direct-link token. `false` (a reinstalled or
        /// reset watch app) makes the phone resend its provisioning; absent
        /// from older builds.
        #[serde(default)]
        direct: Option<bool>,
    },
    /// Watch app foreground state; raises or lowers the update rate.
    Activity {
        #[serde(default)]
        foreground: bool,
        #[serde(default)]
        page: Option<String>,
        #[serde(default)]
        app: Option<super::watch_app::WatchApp>,
    },
    /// A settings edit made on the watch.
    Settings { settings: serde_json::Value },
    /// The map tiles the watch holds now (`z/x/y` keys), so the phone sends
    /// only the missing ones. `set` is the manifest it last received.
    Tiles {
        #[serde(default)]
        set: Option<String>,
        #[serde(default)]
        have: Vec<String>,
    },
    /// Recovery search: the watch user turned sharing the watch's track on
    /// or off (the phone sends the opt-in to the station).
    SearchShare { sharing: bool },
    /// Recovery search: fixes the watch recorded while opted in, with the
    /// watch's own sequence numbers (docs/watch-companion.md).
    SearchTrack {
        session_id: String,
        #[serde(default)]
        points: Vec<super::search_relay::WatchFix>,
    },
    /// The station refused the watch's direct link: `reason` `token` (HTTP
    /// 401: the token the watch holds is not valid there) or `certificate`
    /// (not the pinned certificate). `seq`: the provisioning the watch
    /// holds (absent before it carried one). The phone resends a newer
    /// provisioning, or issues a new token (`direct::on_rejected`).
    DirectRejected {
        reason: String,
        #[serde(default)]
        seq: Option<u64>,
    },
}

impl WatchMessage {
    pub fn parse(json: &str) -> Option<Self> {
        if json.len() > MAX_MESSAGE_BYTES {
            return None;
        }
        let value: serde_json::Value = serde_json::from_str(json).ok()?;
        if value.get("v").and_then(|v| v.as_u64()) != Some(PROTOCOL_VERSION as u64) {
            return None;
        }
        serde_json::from_value(value).ok()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn watch_messages_parse_strictly() {
        assert_eq!(
            WatchMessage::parse(r#"{"v":1,"type":"hello"}"#),
            Some(WatchMessage::Hello {
                app: None,
                direct: None
            })
        );
        assert_eq!(
            WatchMessage::parse(r#"{"v":1,"type":"hello","direct":false}"#),
            Some(WatchMessage::Hello {
                app: None,
                direct: Some(false)
            })
        );
        assert_eq!(
            WatchMessage::parse(
                r#"{"v":1,"type":"hello","app":{"platform":"watchos","version":"0.4.0","build":"43"}}"#
            ),
            Some(WatchMessage::Hello {
                app: Some(super::super::watch_app::WatchApp {
                    platform: "watchos".into(),
                    version: "0.4.0".into(),
                    build: "43".into(),
                }),
                direct: None,
            })
        );
        assert_eq!(
            WatchMessage::parse(r#"{"v":1,"type":"activity","foreground":true,"page":"compass"}"#),
            Some(WatchMessage::Activity {
                foreground: true,
                page: Some("compass".into()),
                app: None,
            })
        );
        assert!(matches!(
            WatchMessage::parse(r#"{"v":1,"type":"settings","settings":{"units":"imperial"}}"#),
            Some(WatchMessage::Settings { .. })
        ));
        assert_eq!(
            WatchMessage::parse(r#"{"v":1,"type":"direct_rejected","reason":"token","seq":7}"#),
            Some(WatchMessage::DirectRejected {
                reason: "token".into(),
                seq: Some(7),
            })
        );
        assert_eq!(
            WatchMessage::parse(r#"{"v":1,"type":"direct_rejected","reason":"certificate"}"#),
            Some(WatchMessage::DirectRejected {
                reason: "certificate".into(),
                seq: None,
            })
        );
        // Wrong version, unknown types and command-shaped payloads are dropped.
        assert_eq!(WatchMessage::parse(r#"{"v":2,"type":"hello"}"#), None);
        assert_eq!(
            WatchMessage::parse(r#"{"v":1,"type":"command","cmd":"Launch"}"#),
            None
        );
        assert_eq!(WatchMessage::parse(r#"{"type":"hello"}"#), None);
        assert_eq!(
            WatchMessage::parse(r#"{"v":1,"type":"tiles","set":"ab12","have":["15/1/2"]}"#),
            Some(WatchMessage::Tiles {
                set: Some("ab12".into()),
                have: vec!["15/1/2".into()]
            })
        );
        assert_eq!(
            WatchMessage::parse(&format!(
                r#"{{"v":1,"type":"hello","pad":"{}"}}"#,
                "x".repeat(MAX_MESSAGE_BYTES)
            )),
            None
        );
    }

    #[test]
    fn catalog_and_pages_follow_settings_order() {
        let mut s = WatchSettings::default();
        s.move_page("compass", true);
        s.toggle_page("propulsion");
        let pages = resolved_pages(&s, &Default::default());
        assert!(pages.iter().all(|p| p.id != "propulsion"));
        let ids: Vec<_> = pages.iter().map(|p| p.id).collect();
        assert_eq!(
            ids,
            vec![
                "dashboard",
                "flight",
                "trajectory",
                "health",
                "actions",
                "compass",
                "voice"
            ]
        );
        assert_eq!(
            catalog(&Default::default()).items.len(),
            registry::ITEMS.len()
        );
        // The Actions page is always in the catalog, also with nothing offered.
        assert!(
            catalog(&Default::default())
                .pages
                .iter()
                .any(|p| p.kind == "actions")
        );
    }
}
