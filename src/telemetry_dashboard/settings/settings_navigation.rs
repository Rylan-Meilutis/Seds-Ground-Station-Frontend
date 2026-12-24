//! Navigation preferences and the dashboard-owned input-selection workflow.
use dioxus::prelude::*;

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(in crate::telemetry_dashboard) enum StationSection {
    Mission,
    Motor,
    Flight,
    /// The simulator's weather sources and manual entry.
    Weather,
    Loadcells,
    Sequences,
    Network,
    Safety,
    Mode,
    /// The administration categories (administrators): each holds its
    /// controls directly, like every other category.
    Users,
    Pairing,
    Locations,
    SequenceAccess,
    PhysicalPanel,
    Power,
}
impl StationSection {
    /// Sections in display order. The station catalogue or settings access
    /// determines which categories are visible to the account.
    pub(super) const ALL: [Self; 15] = [
        Self::Mission,
        Self::Motor,
        Self::Loadcells,
        Self::Sequences,
        Self::Flight,
        Self::Weather,
        Self::Network,
        Self::Safety,
        Self::Mode,
        Self::Users,
        Self::Pairing,
        Self::Locations,
        Self::SequenceAccess,
        Self::PhysicalPanel,
        Self::Power,
    ];
    pub(super) fn key(self) -> &'static str {
        match self {
            Self::Mission => "mission",
            Self::Motor => "motor",
            Self::Flight => "flight",
            Self::Weather => "weather",
            Self::Loadcells => "loadcells",
            Self::Sequences => "sequences",
            Self::Network => "network",
            Self::Safety => "safety",
            Self::Mode => "mode",
            Self::Users => "users",
            Self::Pairing => "pairing",
            Self::Locations => "locations",
            Self::SequenceAccess => "sequence_access",
            Self::PhysicalPanel => "physical_panel",
            Self::Power => "power",
        }
    }
    /// The one-line summary under the category row: what the section holds
    /// (section_descriptions, checked against the section's code).
    pub(super) fn summary(self) -> String {
        super::section_descriptions::station(self.key())
    }
    /// The Motor page exists only when this station supplies its catalogue content.
    pub(super) fn offered(self, catalogue: bool, access: bool) -> bool {
        catalogue || (self != Self::Motor && access)
    }
    /// The category row's icon (an SVG path in a 24 x 24 box).
    pub(super) fn icon(self) -> &'static str {
        match self {
            Self::Mission => {
                "M8 3h8 M10 3v5l-5 9a3 3 0 0 0 2.6 4.5h8.8A3 3 0 0 0 19 17l-5-9V3 M7 15h10"
            }
            Self::Motor => "M4 3h10l6 6v12H4z M14 3v6h6",
            Self::Loadcells => "M4 20h16 M6 20v-5h12v5 M12 15V5 M8 5h8",
            Self::Sequences => "M4 6h10 M4 12h16 M4 18h7 M17 4v4 M14 16v4",
            Self::Flight => "M12 2c3 3 4 7 4 11l-4 4-4-4c0-4 1-8 4-11z M8 13l-3 4h4 M16 13l3 4h-4",
            Self::Weather => "M7 18h10a4 4 0 0 0 .5-8 6 6 0 0 0-11.4 1.5A3.5 3.5 0 0 0 7 18z",
            Self::Network => "M12 20a8 8 0 1 0 0-16 8 8 0 0 0 0 16z M12 8v4l3 2",
            Self::Safety => "M12 3l8 3v6c0 5-3.5 8-8 9-4.5-1-8-4-8-9V6z",
            Self::Mode => "M4 7h10 M18 7h2 M4 17h4 M12 17h8 M16 5v4 M10 15v4",
            Self::Users => "M12 12a4 4 0 1 0 0-8 4 4 0 0 0 0 8z M4 21c1-4 4-6 8-6s7 2 8 6",
            Self::Pairing => "M9 15l6-6 M7 11l-2 2a3 3 0 0 0 4 4l2-2 M13 7l2-2a3 3 0 0 1 4 4l-2 2",
            Self::Locations => {
                "M12 21s-6-5.5-6-11a6 6 0 0 1 12 0c0 5.5-6 11-6 11z M12 12a2 2 0 1 0 0-4 2 2 0 0 0 0 4z"
            }
            Self::SequenceAccess => "M6 11V8a6 6 0 0 1 12 0v3 M5 11h14v10H5z",
            Self::PhysicalPanel => "M4 5h16v14H4z M8 9h2 M14 9h2 M8 14h8",
            Self::Power => "M12 3v9 M7 6a7 7 0 1 0 10 0",
        }
    }
    pub(super) fn label(self) -> &'static str {
        match self {
            Self::Mission => "Fill & launch",
            Self::Motor => "Motor",
            Self::Flight => "Flight",
            Self::Weather => "Weather",
            Self::Loadcells => "Loadcells",
            Self::Sequences => "Sequences & limits",
            Self::Network => "Network & clocks",
            Self::Safety => "Safety",
            Self::Mode => "Mode",
            Self::Users => "Users and permissions",
            Self::Pairing => "Station pairing",
            Self::Locations => "Station locations",
            Self::SequenceAccess => "Sequence access",
            Self::PhysicalPanel => "Physical panel",
            Self::Power => "Station power",
        }
    }
}
pub(super) fn normalize_scope(value: &str) -> &'static str {
    if value == "station" {
        "station"
    } else {
        "client"
    }
}
// Where Settings is open lives in memory only: it survives a trip to the
// background, a reconnect and the layout editor, and a new start of the app
// or a deliberate close always begins at the root on Client (msg122, msg167).
// Older versions saved it; those keys are removed and never read.
const LEGACY_NAVIGATION_KEYS: [&str; 4] = [
    "settings-scope",
    "station-settings-section",
    "station-settings-open",
    "settings-client-section",
];
fn forget_legacy_navigation() {
    for key in LEGACY_NAVIGATION_KEYS {
        if super::persist::get_string(key).is_some() {
            super::persist::_remove(key);
        }
    }
}
pub(in crate::telemetry_dashboard) static SCOPE: GlobalSignal<String> = Signal::global(|| {
    forget_legacy_navigation();
    "client".into()
});
pub(super) static SECTION: GlobalSignal<StationSection> =
    Signal::global(|| StationSection::Mission);
/// The open Client section; empty for the list of sections.
pub(super) static CLIENT_SECTION: GlobalSignal<String> = Signal::global(String::new);
pub(in crate::telemetry_dashboard) static CALIBRATION_REQUEST: GlobalSignal<u64> =
    Signal::global(|| 0);
/// Whether a side (Client or Ground Station) has been entered. False on a
/// station's dashboard: the first page is the choice between the two.
pub(super) static CHOSEN: GlobalSignal<bool> = Signal::global(|| false);
/// Whether this Settings opened on a station's dashboard (the choice page
/// exists). Captured when Settings opens: a connection that comes or goes
/// while it is open applies the next time it opens.
pub(super) static NAV_CONNECTED: GlobalSignal<bool> = Signal::global(|| false);
/// A wide window: the side's list stays beside the open page.
pub(in crate::telemetry_dashboard) static WIDE: GlobalSignal<bool> = Signal::global(|| false);
/// Enters a side (Client or Ground Station).
pub(in crate::telemetry_dashboard) fn select_scope(scope: &str) {
    let scope = normalize_scope(scope);
    clear_file_details_focus();
    if SCOPE.peek().as_str() != scope {
        *SCOPE.write() = scope.into();
    }
    if !*CHOSEN.peek() {
        *CHOSEN.write() = true;
    }
}
/// The first page: the Client / Ground Station choice on a station's
/// dashboard, otherwise the Client list.
#[cfg(test)]
pub(super) fn at_choice() -> bool {
    *NAV_CONNECTED.read() && !*CHOSEN.read()
}
/// Whether a Ground Station category's page is open (false: the list of
/// categories, like Client settings).
pub(in crate::telemetry_dashboard) static SECTION_OPEN: GlobalSignal<bool> =
    Signal::global(|| false);
/// Opens a Ground Station category's page.
pub(in crate::telemetry_dashboard) fn select_section(section: StationSection) {
    clear_file_details_focus();
    *SECTION.write() = section;
    *SECTION_OPEN.write() = true;
}
/// Back to the list of Ground Station categories.
pub(super) fn close_section() {
    clear_file_details_focus();
    *SECTION_OPEN.write() = false;
}
/// Opens one Client section (tests start on a section this way).
#[cfg(test)]
pub(in crate::telemetry_dashboard) fn open_client_section(section: &str) {
    select_scope("client");
    *CLIENT_SECTION.write() = section.to_owned();
}
/// Whether Settings shows a section page (false: a list).
#[cfg(test)]
pub(super) fn in_section() -> bool {
    if SCOPE.read().as_str() == "station" {
        *SECTION_OPEN.read()
    } else {
        !CLIENT_SECTION.read().is_empty()
    }
}
/// Back: one level up. A page goes to its side's list; a side's list to
/// the choice page (on a station's dashboard).
pub(super) fn go_back() {
    let in_page = if SCOPE.peek().as_str() == "station" {
        *SECTION_OPEN.peek()
    } else {
        !CLIENT_SECTION.peek().is_empty()
    };
    if in_page && !*WIDE.peek() {
        go_to_side();
    } else if *NAV_CONNECTED.peek() {
        go_to_choice();
    }
}
/// The open side's list.
pub(super) fn go_to_side() {
    clear_file_details_focus();
    if SCOPE.peek().as_str() == "station" {
        close_section();
    } else if !CLIENT_SECTION.peek().is_empty() {
        *CLIENT_SECTION.write() = String::new();
    }
}
/// The choice page (on a station's dashboard).
pub(super) fn go_to_choice() {
    go_to_side();
    if SCOPE.peek().as_str() == "station" && *SECTION_OPEN.peek() {
        *SECTION_OPEN.write() = false;
    }
    if *CHOSEN.peek() {
        *CHOSEN.write() = false;
    }
}
/// Forms in Settings with changes that are not saved yet, by name. Leaving
/// the page with Back, the path or Close asks first, so nothing is lost
/// silently (msg122).
pub(super) static UNSAVED: GlobalSignal<std::collections::BTreeSet<String>> =
    Signal::global(std::collections::BTreeSet::new);
/// Marks a form as holding unsaved changes while `dirty` is true and while
/// it is shown.
pub(super) fn use_unsaved_changes(name: String, dirty: bool) {
    let key = use_hook(|| name.clone());
    use_effect(use_reactive((&dirty,), {
        let key = key.clone();
        move |(dirty,)| {
            let held = UNSAVED.peek().contains(&key);
            if dirty && !held {
                UNSAVED.write().insert(key.clone());
            } else if !dirty && held {
                UNSAVED.write().remove(&key);
            }
        }
    }));
    use_drop(move || {
        if UNSAVED.peek().contains(&key) {
            UNSAVED.write().remove(&key);
        }
    });
}
/// Where a guarded leave goes once the user discards the changes.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Leave {
    /// One level up (Back).
    Back,
    /// The choice page.
    Root,
    /// The open side's list.
    Side,
    /// Another Ground Station category (its row in the list beside the page).
    Section(StationSection),
    Close,
}
/// A leave waiting for the user's answer about unsaved changes.
pub(super) static LEAVE_REQUEST: GlobalSignal<Option<Leave>> = Signal::global(|| None);
/// Whether a form in Settings holds unsaved changes.
pub(in crate::telemetry_dashboard) fn has_unsaved() -> bool {
    !UNSAVED.peek().is_empty()
}
/// Whether the header (which asks about unsaved changes) is shown.
pub(super) static HEADER_SHOWN: GlobalSignal<bool> = Signal::global(|| false);
/// A way out from outside the header (a row in the list beside the page):
/// with unsaved changes it asks first, through the header, and returns
/// false; otherwise the caller goes ahead.
pub(super) fn may_leave(leave: Leave) -> bool {
    if has_unsaved() && *HEADER_SHOWN.peek() {
        *LEAVE_REQUEST.write() = Some(leave);
        false
    } else {
        true
    }
}
/// Opens another Ground Station category, asking first about unsaved changes.
pub(super) fn leave_to_section(section: StationSection) -> bool {
    // The open page itself (a part of it): nothing is left.
    let here = *SECTION_OPEN.peek() && *SECTION.peek() == section;
    let go = here || may_leave(Leave::Section(section));
    if go {
        select_section(section);
    }
    go
}
/// Away from a station Settings shows Client only: a Ground Station place
/// kept by "Reopen Settings where I left off" is dropped, so Back, the path
/// and Escape act on what is shown.
pub(super) fn settle_without_station() {
    if SCOPE.peek().as_str() != "client" {
        *SCOPE.write() = "client".into();
    }
    if *SECTION_OPEN.peek() {
        *SECTION_OPEN.write() = false;
    }
}
/// Leaving a station's dashboard: its Ground Station place is never kept.
pub(in crate::telemetry_dashboard) fn forget_station_place() {
    forget_place();
    if SCOPE.peek().as_str() == "station" {
        settle_without_station();
        if *CHOSEN.peek() {
            *CHOSEN.write() = false;
        }
    }
}
/// Closing Settings from outside its header (the backdrop): asks first when a
/// form holds unsaved changes. Returns true when Settings may close now.
pub(in crate::telemetry_dashboard) fn may_close_now() -> bool {
    if has_unsaved() {
        *LEAVE_REQUEST.write() = Some(Leave::Close);
        false
    } else {
        true
    }
}
/// "Settings" in the path: the root on Client.
pub(super) fn go_to_root() {
    go_to_choice();
}
/// A deliberate close forgets the place: the next open starts at the root
/// on Client. Direct links set their place just before they open Settings.
/// Client > General > "Reopen Settings where I left off" (off by default):
/// when on, a close keeps the open page for the next open.
pub(super) const REOPEN_WHERE_LEFT_KEY: &str = "settings-reopen-where-left";
pub(super) static REOPEN_WHERE_LEFT: GlobalSignal<bool> =
    Signal::global(|| super::persist::get_string(REOPEN_WHERE_LEFT_KEY).as_deref() == Some("1"));
pub(in crate::telemetry_dashboard) fn set_reopen_where_left(on: bool) {
    *REOPEN_WHERE_LEFT.write() = on;
    super::persist::set_string(REOPEN_WHERE_LEFT_KEY, if on { "1" } else { "0" });
}
pub(in crate::telemetry_dashboard) fn forget_place() {
    clear_file_details_focus();
    if LEAVE_REQUEST.peek().is_some() {
        *LEAVE_REQUEST.write() = None;
    }
    if *REOPEN_WHERE_LEFT.peek() {
        return;
    }
    if *CHOSEN.peek() {
        *CHOSEN.write() = false;
    }
    if SCOPE.peek().as_str() != "client" {
        *SCOPE.write() = "client".into();
    }
    if !CLIENT_SECTION.peek().is_empty() {
        *CLIENT_SECTION.write() = String::new();
    }
    if *SECTION_OPEN.peek() {
        *SECTION_OPEN.write() = false;
    }
}
/// Open the procedure page without changing remembered settings preferences.
pub(super) fn open_calibration() {
    let request = (*CALIBRATION_REQUEST.peek()).saturating_add(1);
    *CALIBRATION_REQUEST.write() = request;
}
/// Bumped to show Data Export (the Recordings panel) from Settings.
pub(in crate::telemetry_dashboard) static BOARD_DATA_TOKENS_REQUEST: GlobalSignal<u64> =
    Signal::global(|| 0);
/// Set with a request; the board SD upload panel takes it when it mounts (or
/// at once when it is already shown), opens and scrolls to its upload tokens.
pub(in crate::telemetry_dashboard) static BOARD_DATA_TOKENS_PENDING: GlobalSignal<bool> =
    Signal::global(|| false);
/// Opens Data Export > Recordings at the board data upload tokens (from the
/// administration settings).
pub(in crate::telemetry_dashboard) fn open_board_data_tokens() {
    *BOARD_DATA_TOKENS_PENDING.write() = true;
    let request = (*BOARD_DATA_TOKENS_REQUEST.peek()).saturating_add(1);
    *BOARD_DATA_TOKENS_REQUEST.write() = request;
}
/// Path shown to accounts that cannot open the admin-only pairing section.
pub(super) const STATION_PAIRING_PATH: &str =
    "Settings \u{2192} Ground Station \u{2192} Station pairing";
/// Bumped to open Settings at the Ground Station category just selected (the
/// former administration console and pairing links land there).
pub(in crate::telemetry_dashboard) static STATION_PAIRING_REQUEST: GlobalSignal<u64> =
    Signal::global(|| 0);
/// Path shown to accounts that cannot open Administration for the pad.
pub(in crate::telemetry_dashboard) const STATION_LOCATIONS_PATH: &str =
    "Settings \u{2192} Ground Station \u{2192} Station locations";
/// Opens Settings > Ground Station > Station locations (the pad, the
/// stations, the FC launch site and the manual rocket position).
pub(in crate::telemetry_dashboard) fn open_station_positions() {
    open_station_category(StationSection::Locations, false);
}
/// The checklist link scrolls to the read-only region once Settings has mounted it.
static FILE_DETAILS_FOCUS: GlobalSignal<bool> = Signal::global(|| false);

pub(in crate::telemetry_dashboard) fn open_station_file_details() {
    open_station_category(StationSection::Motor, false);
    *FILE_DETAILS_FOCUS.write() = true;
}

fn clear_file_details_focus() {
    if *FILE_DETAILS_FOCUS.peek() {
        *FILE_DETAILS_FOCUS.write() = false;
    }
}

pub(in crate::telemetry_dashboard) fn take_file_details_focus() -> bool {
    let pending = *FILE_DETAILS_FOCUS.peek();
    clear_file_details_focus();
    pending
}

/// Settings > Ground Station at `section`, from anywhere in the app.
fn open_station_category(section: StationSection, scroll_pairing: bool) {
    select_scope("station");
    select_section(section);
    let request = (*STATION_PAIRING_REQUEST.peek()).saturating_add(1);
    *STATION_PAIRING_SCROLL.write() = scroll_pairing;
    *STATION_PAIRING_REQUEST.write() = request;
}
static STATION_PAIRING_SCROLL: GlobalSignal<bool> = Signal::global(|| false);
pub(super) fn open_station_pairing() {
    open_station_category(StationSection::Pairing, true);
}
/// The pairing section consumes one pending scroll when it mounts.
pub(in crate::telemetry_dashboard) fn take_station_pairing_scroll() -> bool {
    let pending = *STATION_PAIRING_SCROLL.peek();
    if pending {
        *STATION_PAIRING_SCROLL.write() = false;
    }
    pending
}
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum StationPairingLink {
    /// Administrators get a button that opens the section.
    Open,
    /// Everyone else gets the path and a pointer to an administrator.
    AskAdministrator,
}
pub(super) fn station_pairing_link(admin: bool) -> StationPairingLink {
    if admin {
        StationPairingLink::Open
    } else {
        StationPairingLink::AskAdministrator
    }
}
/// RRLS primary-control messages that a pairing fixes.
pub(in crate::telemetry_dashboard) fn proxy_needs_pairing(paired: bool, reason: &str) -> bool {
    !paired || reason.to_ascii_lowercase().contains("pair")
}
fn current_account_is_admin() -> bool {
    crate::auth::current_status()
        .roles
        .iter()
        .any(|role| role == "admin")
}
/// "Open Station pairing" for administrators; the menu path otherwise.
#[component]
pub(in crate::telemetry_dashboard) fn StationPairingShortcut() -> Element {
    match station_pairing_link(current_account_is_admin()) {
        StationPairingLink::Open => rsx! {
            button {r#type:"button",class:"gs26-station-pairing-link",style:"min-height:44px;padding:8px 14px;border-radius:10px;font:inherit;",
                onclick:move |_|open_station_pairing(),"Open Station pairing"}
        },
        StationPairingLink::AskAdministrator => rsx! {
            p {class:"gs26-station-pairing-hint",style:"margin:4px 0 0;font-size:13px;",
                "An administrator can pair this station in {STATION_PAIRING_PATH}."}
        },
    }
}
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub(in crate::telemetry_dashboard) enum InputSelectionStatus {
    #[default]
    Ready,
    Pending(String),
    Confirmed(String),
    Unconfirmed {
        requested: String,
        detail: String,
    },
    Retired(String),
}
impl InputSelectionStatus {
    pub(super) fn captures_blocked(&self) -> bool {
        !matches!(self, Self::Ready | Self::Confirmed(_))
    }
    pub(in crate::telemetry_dashboard) fn pending(&self) -> bool {
        matches!(self, Self::Pending(_))
    }
    /// An unconfirmed write (for example one the station refused with 409
    /// while a board reset closed admission) does not block the operator:
    /// any explicit choice, the same input or the other one, is sent as a new
    /// write whose response settles it. Only a write still in flight waits.
    pub(super) fn accepts_request(&self) -> bool {
        !self.pending()
    }
    /// A station readback that settles an unconfirmed write: the station
    /// reports its own saved selection and the DAQ's reports agree with it
    /// ("synced"). Calibration then follows the input both actually use.
    /// `choices` are the values the station offers for the setting: any other
    /// reported value is never adopted.
    pub(super) fn resolved_by_readback(
        &self,
        status: &Kg50BoardStatus,
        choices: &[String],
    ) -> Option<Self> {
        (matches!(self, Self::Unconfirmed { .. })
            && status.state == "synced"
            && choices.contains(&status.selected))
        .then(|| Self::Confirmed(status.selected.clone()))
    }
}
#[derive(Clone, Copy, PartialEq)]
pub(in crate::telemetry_dashboard) struct CalibrationContext {
    pub(in crate::telemetry_dashboard) input_epoch: Signal<u64>,
    pub(in crate::telemetry_dashboard) selection: Signal<InputSelectionStatus>,
    pub(in crate::telemetry_dashboard) locked: Signal<bool>,
    pub(in crate::telemetry_dashboard) request: EventHandler<String>,
    /// The input setting the last (or next) request is for: one operation at
    /// a time across all load-cell input settings.
    pub(in crate::telemetry_dashboard) target: Signal<Option<InputTarget>>,
    retained_owner: Signal<Option<std::rc::Rc<super::recording_download::ExportOwner>>>,
}
impl CalibrationContext {
    pub(in crate::telemetry_dashboard) fn owner_current(self) -> bool {
        self.retained_owner
            .read()
            .as_ref()
            .is_none_or(|owner| owner.is_current())
    }
    pub(in crate::telemetry_dashboard) fn captures_blocked(self) -> bool {
        self.selection.read().captures_blocked() || !self.owner_current()
    }
    /// Settle an unconfirmed write from a station readback taken while the
    /// selection epoch stayed `epoch`. Returns the confirmed input.
    pub(in crate::telemetry_dashboard) fn settle_from_readback(
        mut self,
        epoch: u64,
        status: &Kg50BoardStatus,
    ) -> Option<String> {
        if *self.input_epoch.peek() != epoch || !self.owner_current() {
            return None;
        }
        let choices = self
            .target
            .peek()
            .as_ref()
            .map(|target| target.choices.clone())
            .unwrap_or_default();
        let next = self
            .selection
            .peek()
            .resolved_by_readback(status, &choices)?;
        let InputSelectionStatus::Confirmed(input) = &next else {
            return None;
        };
        let input = input.clone();
        self.selection.set(next);
        Some(input)
    }
    /// A fresh read can replace a KNOWN prior selection, never acknowledge an
    /// uncertain or pending write. Called only by explicit page Reload.
    pub(in crate::telemetry_dashboard) fn can_retry_read(self) -> bool {
        matches!(
            &*self.selection.peek(),
            InputSelectionStatus::Ready | InputSelectionStatus::Confirmed(_)
        )
    }
    pub(in crate::telemetry_dashboard) fn prepare_read_retry(mut self) -> bool {
        if !self.can_retry_read() {
            return false;
        }
        self.retained_owner.set(None);
        self.selection.set(InputSelectionStatus::Ready);
        true
    }
}
/// Local editor lifetime only; this is not backend or command authority.
#[derive(Clone, Copy, PartialEq)]
pub(in crate::telemetry_dashboard) struct CalibrationEditorOwner {
    input_epoch: Signal<u64>,
    pub(in crate::telemetry_dashboard) revision: Signal<u64>,
    pub(super) retired: Signal<Option<u64>>,
}
pub(in crate::telemetry_dashboard) fn use_calibration_editor_owner(
    input_epoch: Signal<u64>,
) -> CalibrationEditorOwner {
    CalibrationEditorOwner {
        input_epoch,
        revision: use_signal(|| 0),
        retired: use_signal(|| None),
    }
}
impl CalibrationEditorOwner {
    pub(in crate::telemetry_dashboard) fn is_retired(self) -> bool {
        *self.retired.read() == Some(*self.input_epoch.read())
    }
    pub(in crate::telemetry_dashboard) fn token(self) -> (u64, u64) {
        (*self.input_epoch.read(), *self.revision.read())
    }
    pub(in crate::telemetry_dashboard) fn retire(mut self, original: (u64, u64)) -> bool {
        let current = (*self.input_epoch.peek(), *self.revision.peek());
        if original != current || current.0 == u64::MAX || current.1 == u64::MAX {
            return false;
        }
        self.retired.set(Some(original.0));
        true
    }
    pub(in crate::telemetry_dashboard) fn invalidate(mut self) -> bool {
        let next = self.revision.peek().saturating_add(1);
        self.revision.set(next);
        next != u64::MAX
    }
    pub(in crate::telemetry_dashboard) fn reload(mut self) -> bool {
        if !self.invalidate() {
            return false;
        }
        self.retired.set(None);
        true
    }
}
#[cfg(all(test, not(target_arch = "wasm32")))]
#[path = "calibration_editor_owner_tests.rs"]
mod calibration_editor_owner_tests;

struct InputSelectionRequest {
    requested: String,
    target: InputTarget,
    epoch: u64,
    owner: std::rc::Rc<super::recording_download::ExportOwner>,
}
/// Which load-cell input setting a request changes, as the station names it
/// (`GET /api/calibration/inputs`).
#[derive(Clone, Debug, PartialEq, Eq)]
pub(in crate::telemetry_dashboard) struct InputTarget {
    /// The settings catalog id; the `POST` reply carries the saved value under it.
    pub(in crate::telemetry_dashboard) setting: String,
    pub(in crate::telemetry_dashboard) endpoint: String,
    /// The values the station offers for it.
    pub(in crate::telemetry_dashboard) choices: Vec<String>,
}
/// The station's selection against the input the DAQ's own reports prove.
#[derive(Clone, Debug, PartialEq, serde::Deserialize)]
pub(in crate::telemetry_dashboard) struct Kg50BoardStatus {
    pub(super) selected: String,
    pub(in crate::telemetry_dashboard) board_input: Option<String>,
    pub(super) board_age_ms: Option<u64>,
    pub(in crate::telemetry_dashboard) state: String,
}
impl Kg50BoardStatus {
    /// The status line, naming inputs with `label` (the station's short labels).
    pub(in crate::telemetry_dashboard) fn text(&self, label: impl Fn(&str) -> String) -> String {
        let selected = label(&self.selected);
        let board = self.board_input.as_deref().map(&label);
        match (self.state.as_str(), board) {
            ("synced", _) => format!("DAQ confirmed: using {selected}."),
            ("syncing", Some(board)) => format!("DAQ is still on {board}. Sending {selected}…"),
            ("mismatch", Some(board)) => format!(
                "DAQ reports {board}, not the selected {selected}. The station keeps sending its selection; check the DAQ link."
            ),
            (_, Some(board)) => format!(
                "DAQ is not reporting. Last reported {board} {} s ago; its current input is unknown.",
                self.board_age_ms.unwrap_or(0) / 1000
            ),
            _ => "DAQ has not reported yet; its input is unknown.".into(),
        }
    }
}
/// One parent-owned operation, captured only when the operator acts. Closing
/// Settings does not destroy its owner; changing station/auth/session still does.
/// Input choices are settings: Actions Disabled does not lock them.
pub(in crate::telemetry_dashboard) fn use_calibration_context() -> CalibrationContext {
    use futures_util::StreamExt;
    use std::sync::atomic::Ordering;
    let alive = super::recording_download::use_export_lifetime();
    let mut input_epoch = use_signal(|| 0_u64);
    let mut selection = use_signal(InputSelectionStatus::default);
    let locked = use_signal(|| false);
    // The result keeps its ORIGINAL owner too: a completed unknown/confirmed
    // operation must never become authority for a replacement station/login.
    let mut retained_owner =
        use_signal(|| None::<std::rc::Rc<super::recording_download::ExportOwner>>);
    let operation_alive = alive.clone();
    let operations = use_coroutine(move |mut rx: UnboundedReceiver<InputSelectionRequest>| {
        let alive = operation_alive.clone();
        async move {
            while let Some(operation) = rx.next().await {
                if !alive.load(Ordering::Acquire) {
                    return;
                }
                if *input_epoch.peek() != operation.epoch {
                    continue;
                }
                let body = serde_json::json!({"input":operation.requested});
                let result =
                    super::station_settings_request::post_captured::<_, serde_json::Value>(
                        &operation.target.endpoint,
                        &body,
                        Ok(operation.owner.clone()),
                    )
                    .await;
                if !alive.load(Ordering::Acquire) {
                    return;
                }
                if *input_epoch.peek() != operation.epoch {
                    continue;
                }
                if !operation.owner.is_current() {
                    // This exact original epoch has settled; a fresh station
                    // confirmation need not rediscover this already-retired Rc.
                    retained_owner.set(None);
                    selection.set(InputSelectionStatus::Retired(
                        "The station, account or connection changed. Confirm the desired input for this station before calibrating.".into()));
                    continue;
                }
                match result {
                    Ok(saved) if saved.get(&operation.target.setting).and_then(|v|v.as_str()) == Some(operation.requested.as_str()) =>
                        selection.set(InputSelectionStatus::Confirmed(operation.requested)),
                    Ok(_) => selection.set(InputSelectionStatus::Unconfirmed {
                        requested:operation.requested,
                        detail:"The station did not confirm the requested input. Confirm that same selection again before calibrating.".into(),
                    }),
                    Err(error) => selection.set(InputSelectionStatus::Unconfirmed {
                        requested:operation.requested,
                        detail:format!("Input selection was not confirmed: {error}. Confirm that same selection again before calibrating."),
                    }),
                }
            }
        }
    });
    let target = use_signal(|| None::<InputTarget>);
    let request = use_callback(move |requested: String| {
        let Some(request_target) = target.peek().clone() else {
            return;
        };
        if !request_target.choices.contains(&requested)
            || !request_target.endpoint.starts_with('/')
            || !crate::auth::can_edit_calibration()
            || *locked.peek()
            || *input_epoch.peek() == u64::MAX
        {
            return;
        }
        // Do not enqueue a replacement while the original bounded await is live.
        if selection.peek().pending() {
            return;
        }
        // A confirmed result on a dropped connection has nothing left to recover,
        // so a station restart must not swallow the operator's next choice.
        let settled = matches!(
            &*selection.peek(),
            InputSelectionStatus::Ready | InputSelectionStatus::Confirmed(_)
        );
        let previous_owner_retired = retained_owner.peek().as_ref().is_some_and(|owner| {
            !owner.is_current() && !(settled && owner.same_station_and_account())
        });
        if previous_owner_retired {
            retained_owner.set(None);
            selection.set(InputSelectionStatus::Retired(
                "The previous input operation belongs to a retired station or account. Confirm this station's current input with a new explicit action.".into()));
            return;
        }
        if !selection.peek().accepts_request() {
            return;
        }
        let request_alive = alive.clone();
        let owner = match super::recording_download::ExportOwner::capture_ordinary_selected(
            move || request_alive.load(Ordering::Acquire),
        ) {
            Ok(owner) => owner,
            Err(_) => {
                selection.set(InputSelectionStatus::Retired(
                    "The input request has no current station/account owner. Reconnect, then confirm the desired input.".into()));
                return;
            }
        };
        let epoch = next_input_epoch(*input_epoch.peek());
        if epoch == u64::MAX {
            return;
        }
        retained_owner.set(Some(owner.clone()));
        input_epoch.set(epoch);
        selection.set(InputSelectionStatus::Pending(requested.clone()));
        if operations
            .tx()
            .unbounded_send(InputSelectionRequest {
                requested,
                target: request_target,
                epoch,
                owner,
            })
            .is_err()
        {
            selection.set(InputSelectionStatus::Retired("Input request worker is unavailable. Reload this view before confirming the input.".into()));
        }
    });
    CalibrationContext {
        input_epoch,
        selection,
        locked,
        request,
        target,
        retained_owner,
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn board_status_text_never_presents_an_unreported_input_as_current() {
        let status = |board: Option<&str>, state: &str| Kg50BoardStatus {
            selected: "p6_differential".into(),
            board_input: board.map(str::to_owned),
            board_age_ms: board.map(|_| 12_000),
            state: state.into(),
        };
        // The station's short labels (`/api/calibration/inputs`).
        let label = |value: &str| match value {
            "amp2" => "AMP2 / P8".to_string(),
            "p6_differential" => "P6 differential".to_string(),
            other => other.to_string(),
        };
        assert_eq!(
            status(Some("p6_differential"), "synced").text(label),
            "DAQ confirmed: using P6 differential."
        );
        assert!(
            status(Some("amp2"), "syncing")
                .text(label)
                .contains("still on AMP2")
        );
        assert!(
            status(Some("amp2"), "mismatch")
                .text(label)
                .contains("not the selected P6")
        );
        let stale = status(Some("amp2"), "no_readback").text(label);
        assert!(
            stale.contains("12 s ago") && stale.contains("unknown"),
            "{stale}"
        );
        assert!(
            status(None, "no_readback")
                .text(label)
                .contains("has not reported")
        );
    }
    #[test]
    fn unknown_scopes_fall_back_and_section_labels_are_distinct() {
        assert_eq!(normalize_scope("unknown"), "client");
        assert_eq!(normalize_scope("station"), "station");
        let labels: std::collections::HashSet<_> =
            StationSection::ALL.iter().map(|s| s.label()).collect();
        assert_eq!(
            labels.len(),
            StationSection::ALL.len(),
            "labels are distinct"
        );
    }
}

/// A local view epoch never wraps into an older calibration selection.
pub(super) fn next_input_epoch(current: u64) -> u64 {
    current.saturating_add(1)
}
#[cfg(test)]
mod input_epoch_tests {
    #[test]
    fn exhaustion_never_reuses_an_old_selection() {
        assert_eq!(super::next_input_epoch(0), 1);
        assert_eq!(super::next_input_epoch(u64::MAX - 1), u64::MAX);
        assert_eq!(super::next_input_epoch(u64::MAX), u64::MAX);
    }
}

#[cfg(test)]
mod station_pairing_link_tests {
    use super::*;
    #[test]
    fn only_administrators_get_the_direct_pairing_button() {
        assert_eq!(station_pairing_link(true), StationPairingLink::Open);
        assert_eq!(
            station_pairing_link(false),
            StationPairingLink::AskAdministrator
        );
        assert!(STATION_PAIRING_PATH.ends_with("Ground Station \u{2192} Station pairing"));
    }
    #[test]
    fn rrls_pairing_messages_offer_the_shortcut() {
        let reason = "Pair this RRLS with the primary (Administration > Station pairing) for authenticated primary commands. Standalone hardware authority is unavailable.";
        assert!(proxy_needs_pairing(true, reason));
        assert!(proxy_needs_pairing(
            false,
            "Paired radio transport is unavailable"
        ));
        assert!(proxy_needs_pairing(
            true,
            "Station pairing is invalid; primary commands are disabled."
        ));
        assert!(!proxy_needs_pairing(true, "Primary is busy"));
    }
    #[test]
    fn open_request_scrolls_once() {
        let mut vdom = VirtualDom::new(|| rsx! {});
        vdom.rebuild_in_place();
        vdom.in_runtime(|| {
            let before = *STATION_PAIRING_REQUEST.peek();
            open_station_pairing();
            assert_eq!(*STATION_PAIRING_REQUEST.peek(), before + 1);
            assert!(take_station_pairing_scroll());
            assert!(!take_station_pairing_scroll());
            // The old console and pairing links land on their categories.
            assert_eq!(*SECTION.peek(), StationSection::Pairing);
            assert!(*SECTION_OPEN.peek());
            assert_eq!(&*SCOPE.peek(), "station");
            open_station_positions();
            assert_eq!(*SECTION.peek(), StationSection::Locations);
            assert_eq!(*STATION_PAIRING_REQUEST.peek(), before + 2);
        });
    }
    #[test]
    fn file_details_link_uses_motor_and_focuses_the_region_only_once() {
        let mut dom = VirtualDom::new(|| rsx! {});
        dom.rebuild_in_place();
        dom.in_runtime(|| {
            let before = *STATION_PAIRING_REQUEST.peek();
            open_station_file_details();
            assert_eq!(*STATION_PAIRING_REQUEST.peek(), before + 1);
            assert_eq!(&*SCOPE.peek(), "station");
            assert_eq!(*SECTION.peek(), StationSection::Motor);
            assert!(*SECTION_OPEN.peek());
            assert!(!take_station_pairing_scroll());
            assert!(take_file_details_focus());
            assert!(!take_file_details_focus());
            open_station_file_details();
            open_station_positions();
            assert!(!take_file_details_focus());
        });
    }
    #[test]
    fn motor_follows_fill_and_launch_only_when_its_catalogue_content_is_available() {
        assert_eq!(
            StationSection::ALL[..2],
            [StationSection::Mission, StationSection::Motor]
        );
        assert_eq!(StationSection::Motor.label(), "Motor");
        assert!(!StationSection::Motor.icon().is_empty());
        for access in [false, true] {
            assert!(!StationSection::Motor.offered(false, access));
            assert!(StationSection::Motor.offered(true, access));
        }
        assert!(StationSection::Mission.offered(false, true));
    }
    #[test]
    fn back_goes_one_level_up_and_a_close_forgets_the_place() {
        let mut dom = VirtualDom::new(|| rsx! {});
        dom.rebuild_in_place();
        dom.in_runtime(|| {
            assert_eq!(&*SCOPE.peek(), "client");
            assert!(!in_section());
            open_client_section("layout");
            assert!(in_section());
            go_back();
            assert!(!in_section());
            assert_eq!(&*SCOPE.peek(), "client");
            // A direct link lands on its page; Back returns to that scope's list.
            open_station_positions();
            assert!(in_section());
            go_back();
            assert_eq!(&*SCOPE.peek(), "station");
            assert!(!*SECTION_OPEN.peek());
            // Closing from a deep page: the next open starts at the root on Client.
            select_section(StationSection::Safety);
            forget_place();
            assert_eq!(&*SCOPE.peek(), "client");
            assert!(!*SECTION_OPEN.peek());
            assert!(CLIENT_SECTION.peek().is_empty());
            open_client_section("general");
            go_to_root();
            assert!(!in_section());
            // On a station's dashboard the first page is the choice: Back
            // from a side's list returns to it, and a close starts there.
            *NAV_CONNECTED.write() = true;
            forget_place();
            assert!(at_choice());
            select_scope("station");
            assert!(!at_choice());
            select_section(StationSection::Safety);
            go_back();
            assert!(
                !*SECTION_OPEN.peek() && !at_choice(),
                "a page goes to its list"
            );
            go_back();
            assert!(at_choice(), "a list goes to the choice");
            select_scope("client");
            open_client_section("map");
            go_to_root();
            assert!(at_choice() && !in_section());
            // A wide window keeps the list beside the page: Back goes to the choice.
            select_scope("client");
            open_client_section("map");
            *WIDE.write() = true;
            go_back();
            assert!(at_choice());
            *WIDE.write() = false;
            *NAV_CONNECTED.write() = false;
        });
    }
    #[test]
    fn a_ground_station_place_kept_for_reopening_is_dropped_away_from_a_station() {
        let mut dom = VirtualDom::new(|| rsx! {});
        dom.rebuild_in_place();
        dom.in_runtime(|| {
            *REOPEN_WHERE_LEFT.write() = true;
            *NAV_CONNECTED.write() = true;
            select_scope("station");
            select_section(StationSection::Safety);
            // A close keeps the place (the toggle is on) ...
            forget_place();
            assert_eq!(&*SCOPE.peek(), "station");
            // ... but leaving the station drops its Ground Station place.
            forget_station_place();
            assert_eq!(&*SCOPE.peek(), "client");
            assert!(!*SECTION_OPEN.peek());
            // Opened away from a station with a stale station place: Client
            // only, and Back acts on the Client page that is shown.
            select_scope("station");
            select_section(StationSection::Safety);
            *NAV_CONNECTED.write() = false;
            settle_without_station();
            open_client_section("map");
            go_back();
            assert!(CLIENT_SECTION.peek().is_empty(), "Back leaves Map");
            assert!(!in_section());
            *REOPEN_WHERE_LEFT.write() = false;
        });
    }
    #[test]
    fn rows_beside_the_page_ask_before_dropping_unsaved_changes() {
        fn dirty_form() -> Element {
            use_unsaved_changes("Motor".into(), true);
            rsx! {}
        }
        let mut dom = VirtualDom::new(dirty_form);
        dom.rebuild_in_place();
        dom.render_immediate_to_vec();
        dom.in_runtime(|| {
            *HEADER_SHOWN.write() = true;
            select_section(StationSection::Motor);
            assert!(!leave_to_section(StationSection::Safety));
            assert_eq!(*SECTION.peek(), StationSection::Motor);
            assert_eq!(
                *LEAVE_REQUEST.peek(),
                Some(Leave::Section(StationSection::Safety))
            );
            *LEAVE_REQUEST.write() = None;
            *HEADER_SHOWN.write() = false;
        });
    }
    #[test]
    fn places_saved_by_older_versions_are_removed_and_never_read() {
        for key in LEGACY_NAVIGATION_KEYS {
            super::super::persist::set_string(key, "station");
        }
        let mut dom = VirtualDom::new(|| rsx! {});
        dom.rebuild_in_place();
        dom.in_runtime(|| {
            assert_eq!(&*SCOPE.peek(), "client");
            assert!(!*SECTION_OPEN.peek());
            assert!(CLIENT_SECTION.peek().is_empty());
        });
        for key in LEGACY_NAVIGATION_KEYS {
            assert_eq!(super::super::persist::get_string(key), None, "{key}");
        }
    }
    #[test]
    fn a_form_with_unsaved_changes_holds_every_way_out_until_it_is_answered() {
        fn dirty_form() -> Element {
            use_unsaved_changes("Fill system supply".into(), true);
            rsx! {}
        }
        fn clean_form() -> Element {
            use_unsaved_changes("Fill system supply".into(), false);
            rsx! {}
        }
        let mut dom = VirtualDom::new(dirty_form);
        dom.rebuild_in_place();
        dom.render_immediate_to_vec();
        dom.in_runtime(|| {
            assert!(has_unsaved());
            assert!(UNSAVED.peek().contains("Fill system supply"));
            // The backdrop asks instead of closing.
            assert!(!may_close_now());
            assert_eq!(*LEAVE_REQUEST.peek(), Some(Leave::Close));
            // A deliberate close that went ahead clears the question.
            forget_place();
            assert_eq!(*LEAVE_REQUEST.peek(), None);
        });
        drop(dom);
        let mut dom = VirtualDom::new(clean_form);
        dom.rebuild_in_place();
        dom.render_immediate_to_vec();
        dom.in_runtime(|| {
            assert!(!has_unsaved());
            assert!(may_close_now());
            assert_eq!(*LEAVE_REQUEST.peek(), None);
        });
    }
}
