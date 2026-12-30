//! Apple Watch / Wear OS companion: settings, account sync, the phone-side
//! publisher and the direct-link provisioning. See docs/watch-companion.md.
use crate::telemetry_dashboard::sleep_ms;
pub(crate) mod account_sync;
pub(crate) mod actions;
pub(crate) mod bridge;
pub(crate) mod direct;
// Reference implementation for the watch ports; the phone only formats ages.
#[cfg_attr(not(test), allow(dead_code))]
pub(crate) mod geodesy;
// The web frontend has no watch bridge: only its stub runtime is used there.
#[cfg_attr(target_arch = "wasm32", allow(dead_code))]
pub(crate) mod map_sync;
// The phone plans and sends the tile set; the view math (visible tiles,
// eviction, auto-fit) is the reference for the watch ports.
pub(crate) mod layout_target;
#[cfg_attr(not(test), allow(dead_code))]
pub(crate) mod map_tiles;
pub(crate) mod phone_status;
pub(crate) mod protocol;
mod publisher;
pub(crate) mod registry;
// The browser build has no watch: only the phone's relay step runs there.
#[cfg_attr(target_arch = "wasm32", allow(dead_code))]
pub(crate) mod search_relay;
pub(crate) mod settings;
mod settings_section;
pub(crate) mod snapshot;
pub(crate) mod station_trust;
pub(crate) mod watch_app;
// Native phone apps only: the browser build has no watch to relay for.
#[cfg(not(target_arch = "wasm32"))]
pub(crate) mod voice_relay;

pub(crate) use phone_status::{PhonePhase, set_phone_phase};
pub(crate) use publisher::note_phone_location;
pub(super) use publisher::use_live_publisher;
pub(crate) use publisher::use_status_publisher;
pub(super) use settings_section::{WatchLinkDiagnostics, WatchSettingsSection};

use account_sync::LocalRecord;
use dioxus::prelude::*;
use settings::{Editor, WatchSettings};
use std::sync::atomic::{AtomicBool, Ordering};

/// The single local copy of the watch settings and its sync metadata.
static WATCH_RECORD: GlobalSignal<LocalRecord> = Signal::global(|| {
    LocalRecord::parse(&super::persist::get_string(account_sync::STORAGE_KEY).unwrap_or_default())
});

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum SyncState {
    LocalOnly,
    Pending,
    Synced,
    Error,
}

impl SyncState {
    pub fn wire(self) -> &'static str {
        match self {
            SyncState::LocalOnly => "local_only",
            SyncState::Pending => "pending",
            SyncState::Synced => "synced",
            SyncState::Error => "error",
        }
    }
    pub fn label(self) -> &'static str {
        match self {
            SyncState::LocalOnly => "Saved on this device; not synced to your account",
            SyncState::Pending => "Saving to your account…",
            SyncState::Synced => "Synced to your account",
            SyncState::Error => "Account sync failed; will retry",
        }
    }
}

static WATCH_SYNC: GlobalSignal<SyncState> = Signal::global(|| SyncState::LocalOnly);
static SYNC_REQUESTED: AtomicBool = AtomicBool::new(true);
static PUBLISH_REQUESTED: AtomicBool = AtomicBool::new(true);

pub(crate) fn current_settings() -> WatchSettings {
    WATCH_RECORD.peek().settings.clone()
}

fn store_record(record: LocalRecord) {
    if let Ok(raw) = serde_json::to_string(&record) {
        super::persist::set_string(account_sync::STORAGE_KEY, &raw);
    }
    *WATCH_RECORD.write() = record;
}

/// Applies an edit made on the phone or received from the watch.
fn apply_edit(edit: WatchSettings, by: Editor) -> bool {
    let mut record = WATCH_RECORD.peek().clone();
    if !record.apply_edit(edit, by, super::current_wallclock_ms()) {
        return false;
    }
    store_record(record);
    if *WATCH_SYNC.peek() != SyncState::LocalOnly {
        *WATCH_SYNC.write() = SyncState::Pending;
    }
    SYNC_REQUESTED.store(true, Ordering::Release);
    PUBLISH_REQUESTED.store(true, Ordering::Release);
    true
}

/// Phone-side edit helper for the Settings section.
pub(crate) fn edit_settings(f: impl FnOnce(&mut WatchSettings)) {
    if !watch_settings_available() {
        return;
    }
    let mut next = current_settings();
    f(&mut next);
    apply_edit(next, Editor::Phone);
}

/// The username of a signed-in, non-anonymous session.
fn signed_in_user(session: Option<&crate::auth::StoredAuthSession>) -> Option<&str> {
    let session = session?;
    if session.session.anonymous {
        return None;
    }
    session
        .session
        .username
        .as_deref()
        .filter(|u| !u.is_empty())
}

/// `base|username` for a signed-in, non-anonymous session.
fn account_key() -> Option<String> {
    let session = crate::auth::current_session();
    let user = signed_in_user(session.as_ref())?;
    Some(format!("{}|{}", super::UrlConfig::base_http(), user))
}

/// This build is a native phone app that ships a watch companion bridge
/// (iOS WatchConnectivity, Android Wear Data Layer). False for the web/wasm
/// frontend and for desktop builds.
pub(crate) const COMPANION_PLATFORM: bool = cfg!(any(target_os = "ios", target_os = "android"));

/// Watch settings exist for a native phone app whose watch has the
/// companion app (a paired watch with the GS app installed), signed in or
/// not: they are kept on the phone and sent to the watch. Account sync of
/// the document additionally needs a named account (`sync_once`), and the
/// direct link a named account the station authorises (`direct_want`).
/// Elsewhere (web, desktop, no watch app) there is no Watch settings UI and
/// snapshots carry the default settings.
pub(crate) fn settings_eligible(companion_platform: bool, link: bridge::LinkState) -> bool {
    companion_platform && link.supported && link.paired && link.installed
}

/// Current eligibility. Skips the native bridge query where there is none.
pub(crate) fn watch_settings_available() -> bool {
    COMPANION_PLATFORM && settings_eligible(COMPANION_PLATFORM, bridge::link_state())
}

/// The settings to send to the watch: the user's own for an eligible user,
/// the defaults for everyone else (persisted settings stay on the device but
/// are neither sent nor applied).
pub(crate) fn effective_settings(eligible: bool) -> WatchSettings {
    if eligible {
        current_settings()
    } else {
        WatchSettings::default()
    }
}

/// One diagnostics line for Settings: the bridge bits and why the Watch
/// tab is shown or hidden.
pub(crate) fn watch_link_diagnostics() -> String {
    let link = bridge::link_state();
    let signed_in = account_key().is_some();
    format!(
        "{} · signed in: {} · Watch settings {} · {}",
        link.debug_text(),
        if signed_in { "yes" } else { "no" },
        phone_status::eligibility_reason(COMPANION_PLATFORM, link),
        map_sync::status_text()
    )
}

/// Live eligibility for the Settings screen. Polls the bridge and session on
/// companion platforms only; elsewhere it is constantly false.
pub(super) fn use_watch_settings_available() -> Signal<bool> {
    let mut available = use_signal(watch_settings_available);
    use_future(move || async move {
        if !COMPANION_PLATFORM {
            return;
        }
        // Settings can be opened before any publisher has started the
        // session (e.g. from the Connect screen); activation is idempotent.
        bridge::start();
        loop {
            sleep_ms(2_000).await;
            let next = watch_settings_available();
            if *available.peek() != next {
                available.set(next);
            }
        }
    });
    available
}

/// One reconciliation round with the account. Never blocks the UI thread
/// for long: at most three GET/POST pairs.
async fn sync_once() {
    use account_sync::*;
    // Only an eligible user's watch document is read from or pushed to the
    // account (never from the web frontend or without the companion app).
    let account = account_key().filter(|_| watch_settings_available());
    let Some(account) = account else {
        *WATCH_SYNC.write() = SyncState::LocalOnly;
        return;
    };
    for _ in 0..3 {
        let server = match super::http_get_json::<ServerDocument>(ENDPOINT).await {
            Ok(doc) => doc,
            Err(error) => {
                *WATCH_SYNC.write() = if is_unsupported(&error) {
                    SyncState::LocalOnly
                } else {
                    SyncState::Error
                };
                return;
            }
        };
        if account_key().as_deref() != Some(account.as_str()) {
            return; // Signed out or switched while waiting.
        }
        let local = WATCH_RECORD.peek().clone();
        let mut record = local.clone();
        match reconcile(&local, &account, &server) {
            Plan::InSync => {}
            Plan::Adopt(settings) => {
                record.settings = settings;
                PUBLISH_REQUESTED.store(true, Ordering::Release);
            }
            Plan::Push(expected) => {
                let update = ServerUpdate {
                    expected_revision: expected,
                    settings: &local.settings,
                };
                match super::http_post_json::<_, ServerDocument>(ENDPOINT, &update).await {
                    Ok(doc) => {
                        let current = WATCH_RECORD.peek().clone();
                        record = current.clone();
                        record.revision = doc.revision;
                        record.account = Some(account);
                        // An edit made during the request stays pending.
                        record.pending = !current.settings.same_content(&local.settings);
                        let state = if record.pending {
                            SyncState::Pending
                        } else {
                            SyncState::Synced
                        };
                        store_record(record);
                        *WATCH_SYNC.write() = state;
                        return;
                    }
                    Err(error) if is_conflict(&error) => continue,
                    Err(error) => {
                        *WATCH_SYNC.write() = if is_unsupported(&error) {
                            SyncState::LocalOnly
                        } else {
                            SyncState::Error
                        };
                        return;
                    }
                }
            }
        }
        // Adopt / InSync: only if nothing was edited meanwhile.
        if WATCH_RECORD.peek().settings != local.settings {
            SYNC_REQUESTED.store(true, Ordering::Release);
            return;
        }
        record.revision = server.revision;
        record.account = Some(account);
        record.pending = false;
        store_record(record);
        *WATCH_SYNC.write() = SyncState::Synced;
        return;
    }
    *WATCH_SYNC.write() = SyncState::Error;
}

/// The GS's watch action list for the signed-in account (`account_key`).
static ACTION_CATALOG: std::sync::Mutex<Option<(String, actions::ActionCatalog)>> =
    std::sync::Mutex::new(None);

/// Watch token held for the direct link, and when issuing last failed.
struct DirectState {
    held: Option<direct::Held>,
    last_failure_ms: Option<i64>,
    /// Last provisioning JSON sent to the watch, before its `seq` was stamped.
    sent: Option<String>,
    /// The `seq` of the last provisioning sent (0: none yet).
    sent_seq: u64,
    /// When a `direct_rejected` from the watch last dropped the token.
    reissued_at_ms: Option<i64>,
}

static DIRECT: std::sync::Mutex<DirectState> = std::sync::Mutex::new(DirectState {
    held: None,
    last_failure_ms: None,
    sent: None,
    sent_seq: 0,
    reissued_at_ms: None,
});

/// The served layout's Actions-tab buttons, per station base URL: the
/// Actions page lists them also for an account that may not send them.
static LAYOUT_ACTIONS: std::sync::Mutex<Option<(String, Vec<actions::LayoutAction>)>> =
    std::sync::Mutex::new(None);

/// Called by the dashboard whenever the served layout changes.
pub(crate) fn note_layout_actions(specs: &[super::layout::ActionSpec]) {
    let base = super::UrlConfig::base_http();
    let list: Vec<actions::LayoutAction> =
        specs.iter().map(actions::LayoutAction::from_spec).collect();
    if let Ok(mut slot) = LAYOUT_ACTIONS.lock() {
        let next = Some((base, list));
        if *slot != next {
            *slot = next;
            PUBLISH_REQUESTED.store(true, Ordering::Release);
        }
    }
}

fn layout_actions() -> Vec<actions::LayoutAction> {
    let base = super::UrlConfig::base_http();
    LAYOUT_ACTIONS
        .lock()
        .ok()
        .and_then(|g| g.clone())
        .filter(|(at, _)| *at == base)
        .map(|(_, list)| list)
        .unwrap_or_default()
}

/// The Actions page's list for the current account and station, grouped
/// like the Actions tab for the station's current mode: the cached GS list
/// for a signed-in account, plus the layout's other watch actions shown
/// disabled with the reason (`actions::with_layout`).
pub(crate) fn catalog_actions() -> actions::ActionCatalog {
    let key = account_key();
    let mode = super::action_sections::OperatingMode::from_snapshot(
        &super::station_mode::OPERATING_MODE.peek(),
    )
    .unwrap_or_else(super::action_sections::OperatingMode::unknown);
    let listed = ACTION_CATALOG
        .lock()
        .ok()
        .and_then(|g| g.clone())
        .filter(|(account, _)| Some(account) == key.as_ref())
        .map(|(_, c)| c);
    let access = match (&key, &listed) {
        (None, _) => actions::Access::SignedOut,
        // The phone's own session status decides whether a loading Abort is
        // offered: a viewer-only account (or no status yet) gets none.
        (Some(_), None) => actions::Access::Loading {
            may_abort: crate::auth::can_send_command("Abort"),
        },
        (Some(_), Some(catalog)) => actions::Access::Listed(catalog),
    };
    actions::with_layout(access, &layout_actions()).arranged(&mode)
}

/// Full cached catalog (with exclusions) for the Settings section.
pub(crate) fn action_catalog() -> Option<actions::ActionCatalog> {
    let key = account_key()?;
    ACTION_CATALOG
        .lock()
        .ok()
        .and_then(|g| g.clone())
        .filter(|(account, _)| *account == key)
        .map(|(_, c)| c)
}

/// Reads `GET /api/watch/actions` for an eligible user. A station without
/// the endpoint offers no actions. False after a transient failure (the
/// last list is kept), so the caller retries soon ([`CatalogRetry`]).
async fn refresh_action_catalog() -> bool {
    let Some(account) = account_key().filter(|_| watch_settings_available()) else {
        if let Ok(mut slot) = ACTION_CATALOG.lock() {
            *slot = None;
        }
        return true;
    };
    let catalog =
        match super::http_get_json::<actions::ActionCatalog>(actions::CATALOG_ENDPOINT).await {
            Ok(catalog) => catalog.sanitized(),
            Err(error) if account_sync::is_unsupported(&error) => actions::ActionCatalog::default(),
            Err(_) => return false, // keep the last list through a transient failure
        };
    if account_key().as_deref() != Some(account.as_str()) {
        return true;
    }
    if let Ok(mut slot) = ACTION_CATALOG.lock() {
        if slot.as_ref().map(|(_, c)| c) != Some(&catalog) {
            PUBLISH_REQUESTED.store(true, Ordering::Release);
        }
        *slot = Some((account, catalog));
    }
    true
}

/// When to read the account's action list again after a failed read: 2 s,
/// 5 s, 10 s, then every 30 s, not only at the next account refresh, so a
/// signed-in watch does not wait long with "Checking your permissions".
/// A switch of account (or station) starts over: no retry of the old
/// account's failure, and the caller syncs the new one at once.
#[derive(Debug, Default)]
pub(super) struct CatalogRetry {
    failures: u32,
    next_ms: f64,
    /// The account key last seen; the outer None before the first.
    account: Option<Option<String>>,
}

impl CatalogRetry {
    const BACKOFF_MS: [f64; 4] = [2_000.0, 5_000.0, 10_000.0, 30_000.0];

    /// A retry is due (only after a failure).
    pub(super) fn due(&self, now_ms: f64) -> bool {
        self.failures > 0 && now_ms >= self.next_ms
    }

    /// Notes the current account key; true when it changed since the last
    /// call (not on the first), and then any pending retry is dropped.
    pub(super) fn account_changed(&mut self, key: Option<String>) -> bool {
        let before = self.account.replace(key.clone());
        let changed = before.is_some_and(|before| before != key);
        if changed {
            self.failures = 0;
            self.next_ms = 0.0;
        }
        changed
    }

    /// Records a read at `now_ms` and whether it got an answer.
    pub(super) fn ran(&mut self, now_ms: f64, ok: bool) {
        if ok {
            self.failures = 0;
            self.next_ms = 0.0;
            return;
        }
        let step = Self::BACKOFF_MS[(self.failures as usize).min(Self::BACKOFF_MS.len() - 1)];
        self.failures = self.failures.saturating_add(1);
        self.next_ms = now_ms + step;
    }
}

fn direct_device_id() -> String {
    if let Some(id) = super::persist::get_string(direct::DEVICE_ID_KEY).filter(|id| !id.is_empty())
    {
        return id;
    }
    let mut random = [0u8; 16];
    let _ = getrandom::fill(&mut random);
    let id = direct::new_device_id(u128::from_le_bytes(random));
    super::persist::set_string(direct::DEVICE_ID_KEY, &id);
    id
}

/// What the direct link needs now: an eligible, signed-in user connected to
/// a station with "Direct link" on.
fn direct_want(eligible: bool) -> Option<direct::Want> {
    let session = crate::auth::current_session();
    let username = signed_in_user(session.as_ref())?.to_string();
    let account = account_key()?;
    let settings = current_settings();
    if !direct_wanted(eligible, settings.direct_link, Some(username.as_str())) {
        return None;
    }
    Some(direct::Want {
        account,
        base: super::UrlConfig::base_http(),
        username,
        station: crate::auth::station_name(),
        skip_tls: super::UrlConfig::_skip_tls_verify(),
        commands: actions::token_commands(&settings, &catalog_actions()),
        voice: settings.voice_wanted(),
    })
}

/// The direct link is asked for only for a named (non-anonymous) account,
/// with the watch app present and "Direct link" on. An anonymous phone keeps
/// and sends the watch's settings but never asks the station for a token;
/// the station issues watch tokens only to a named account it authorised.
fn direct_wanted(eligible: bool, direct_link: bool, named_user: Option<&str>) -> bool {
    eligible && direct_link && named_user.is_some_and(|u| !u.is_empty())
}

/// The watch token this phone holds now (the voice relay uses it).
#[cfg_attr(target_arch = "wasm32", allow(dead_code))]
fn direct_held() -> Option<direct::Held> {
    DIRECT.lock().ok().and_then(|state| state.held.clone())
}

/// The watch says it holds no direct-link token (a reinstalled watch app):
/// the next direct tick sends the provisioning again even though it did
/// not change.
pub(crate) fn provision_needed() {
    if let Ok(mut state) = DIRECT.lock() {
        state.sent = None;
    }
}

/// The station certificate's fingerprint for the watch's direct link: the
/// one the phone read (`station_trust`, only for a station it skips
/// verification for).
fn direct_pin(held: Option<&direct::Held>) -> Option<String> {
    let base = &held?.want.base;
    Some(station_trust::station_trust(base).tls_sha256).filter(|pin| !pin.is_empty())
}

/// Sends the provisioning message when it changed, or when the watch asked
/// for it again (`provision_needed`), stamped with a new `seq`.
fn send_provision(held: Option<&direct::Held>, state: &mut DirectState) {
    let pin = direct_pin(held);
    let mut message = direct::provision(held, pin.as_deref());
    let Ok(json) = serde_json::to_string(&message) else {
        return;
    };
    if state.sent.as_deref() == Some(json.as_str()) {
        return;
    }
    message.seq = direct::next_seq(state.sent_seq, super::current_wallclock_ms());
    let Ok(stamped) = serde_json::to_string(&message) else {
        return;
    };
    bridge::provision(&stamped);
    state.sent = Some(json);
    state.sent_seq = message.seq;
}

/// The watch reports that the station refused its direct link
/// (`direct_rejected`): resend the current provisioning when the watch
/// holds an older one or the certificate changed, or drop a refused token
/// so the next direct tick issues a new one (`direct::on_rejected`).
pub(crate) fn direct_rejected(reason: &str, seq: Option<u64>) {
    let now = super::current_wallclock_ms();
    let Ok(mut state) = DIRECT.lock() else { return };
    let sent_seq = (state.sent_seq > 0).then_some(state.sent_seq);
    let step = direct::on_rejected(
        reason,
        seq,
        sent_seq,
        state.held.is_some(),
        now,
        state.reissued_at_ms,
    );
    crate::debug_log::append(&format!(
        "[watch] direct link refused by the station ({reason}, watch seq {seq:?}, sent {sent_seq:?}): {step:?}"
    ));
    match step {
        direct::Rejection::Resend => {
            if reason == "certificate"
                && let Some(held) = state.held.as_ref()
            {
                station_trust::read_again(&held.want.base);
            }
            state.sent = None;
        }
        direct::Rejection::Reissue => {
            state.held = None;
            state.sent = None;
            state.last_failure_ms = None;
            state.reissued_at_ms = Some(now);
        }
        direct::Rejection::Ignore => {}
    }
}

/// Issues, refreshes or drops the watch token. Runs in the dashboard
/// publisher, where the phone has a session with the station.
async fn direct_tick(eligible: bool) {
    let want = direct_want(eligible);
    let now = super::current_wallclock_ms();
    let (step, held) = {
        let Ok(state) = DIRECT.lock() else { return };
        (
            direct::plan(
                state.held.as_ref(),
                want.as_ref(),
                now,
                state.last_failure_ms,
            ),
            state.held.clone(),
        )
    };
    match step {
        direct::Step::Keep => {
            if let Ok(mut state) = DIRECT.lock() {
                let held = state.held.clone();
                send_provision(held.as_ref(), &mut state);
            }
        }
        direct::Step::Issue => {
            let Some(want) = want else { return };
            let device_id = direct_device_id();
            let request = direct::IssueRequest {
                device_id: &device_id,
                commands: &want.commands,
                voice: want.voice,
            };
            let result =
                super::http_post_json::<_, direct::Grant>(direct::TOKEN_ENDPOINT, &request).await;
            let Ok(mut state) = DIRECT.lock() else { return };
            match result {
                // Still the same station and account after the request.
                Ok(grant) if direct_want(eligible).is_some_and(|w| w.account == want.account) => {
                    state.held = Some(direct::Held { want, grant });
                    state.last_failure_ms = None;
                }
                Ok(_) => {}
                Err(error) => {
                    state.last_failure_ms = Some(now);
                    let line = format!("[watch] direct link token: {error}");
                    crate::debug_log::append(&line);
                    if account_sync::is_unsupported(&error) {
                        // Station without watch tokens: the watch stays phone-only.
                        state.held = None;
                    }
                }
            }
            let held = state.held.clone();
            send_provision(held.as_ref(), &mut state);
        }
        direct::Step::Drop => {
            if let Some(held) = held
                && account_key().as_deref() == Some(held.want.account.as_str())
            {
                // Still signed in (direct link turned off, watch removed):
                // revoke on the GS. Sign-out revokes it there by itself.
                let request = direct::RevokeRequest {
                    device_id: &held.grant.device_id,
                };
                let _ = super::http_post_json::<_, serde_json::Value>(
                    direct::REVOKE_ENDPOINT,
                    &request,
                )
                .await;
            }
            if let Ok(mut state) = DIRECT.lock() {
                state.held = None;
                send_provision(None, &mut state);
            }
        }
    }
}

/// Without a dashboard: forget the token once the user signed out or the
/// account changed, and tell the watch.
fn direct_check_account() {
    let key = account_key();
    let Ok(mut state) = DIRECT.lock() else { return };
    let stale = state
        .held
        .as_ref()
        .is_some_and(|held| key.as_deref() != Some(held.want.account.as_str()));
    if stale || (key.is_none() && state.sent.is_none()) {
        state.held = None;
        send_provision(None, &mut state);
    }
}

/// Settings line: whether the watch can reach the station by itself.
pub(crate) fn direct_status_text() -> String {
    let Ok(state) = DIRECT.lock() else {
        return String::new();
    };
    match &state.held {
        Some(held) => {
            let mut actions = if held.grant.commands.is_empty() {
                "read-only".to_string()
            } else {
                format!("actions: {}", held.grant.commands.join(", "))
            };
            if held.grant.voice {
                actions.push_str(", voice chat");
            } else if held.want.voice {
                actions.push_str(", no voice permission");
            }
            format!(
                "Watch can reach {} directly ({actions})",
                direct_address(&held.want.base)
            )
        }
        None if state.last_failure_ms.is_some() => {
            "Direct link unavailable: the station did not issue a watch token".into()
        }
        None => "Direct link not set up (needs a signed-in station connection)".into(),
    }
}

fn direct_address(base: &str) -> String {
    phone_status::station_address(base)
}

/// Revokes this phone's watch token now (Settings button). A new one is
/// issued on the next round if the direct link stays on.
pub(crate) async fn revoke_direct_link() {
    let held = DIRECT.lock().ok().and_then(|s| s.held.clone());
    if let Some(held) = held {
        let request = direct::RevokeRequest {
            device_id: &held.grant.device_id,
        };
        let _ =
            super::http_post_json::<_, serde_json::Value>(direct::REVOKE_ENDPOINT, &request).await;
    }
    if let Ok(mut state) = DIRECT.lock() {
        state.held = None;
        // Do not reissue at once.
        state.last_failure_ms = Some(super::current_wallclock_ms());
        send_provision(None, &mut state);
    }
}

#[cfg(test)]
mod eligibility_tests {
    use super::bridge::LinkState;
    use super::*;
    use crate::auth::{SessionStatus, StoredAuthSession};

    fn session(username: Option<&str>, anonymous: bool) -> StoredAuthSession {
        StoredAuthSession {
            token: "t".into(),
            session: SessionStatus {
                authenticated: true,
                anonymous,
                username: username.map(str::to_owned),
                ..SessionStatus::default()
            },
            remember_me: false,
        }
    }

    #[test]
    fn signed_in_means_a_named_non_anonymous_session() {
        assert_eq!(signed_in_user(None), None);
        assert_eq!(
            signed_in_user(Some(&session(Some("ada"), false))),
            Some("ada")
        );
        assert_eq!(signed_in_user(Some(&session(Some("ada"), true))), None);
        assert_eq!(signed_in_user(Some(&session(Some(""), false))), None);
        assert_eq!(signed_in_user(Some(&session(None, false))), None);
    }

    /// Every combination of platform and watch link state: a companion
    /// platform with the watch app installed on a paired watch is eligible,
    /// signed in or not (an anonymous phone still keeps and sends the
    /// watch's settings; account sync and the direct link need a named
    /// account, see `account_and_direct_need_a_named_account`).
    /// Reachability does not matter.
    #[test]
    fn gating_matrix() {
        for platform in [false, true] {
            for bits in 0..16 {
                let link = LinkState::from_bits(bits);
                let expected = platform && link.supported && link.paired && link.installed;
                assert_eq!(
                    settings_eligible(platform, link),
                    expected,
                    "platform={platform} bits={bits}"
                );
            }
        }
        let installed = LinkState::from_bits(1 | 2 | 4);
        assert!(settings_eligible(true, installed));
        assert!(settings_eligible(true, LinkState::from_bits(15)));
        // Web/desktop, no paired watch, watch app missing.
        assert!(!settings_eligible(false, LinkState::from_bits(15)));
        assert!(!settings_eligible(true, LinkState::from_bits(1)));
        assert!(!settings_eligible(true, LinkState::from_bits(1 | 2 | 8)));
    }

    /// Anonymous phone (connected, not signed in): settings are eligible,
    /// but there is no account to sync with and no direct link to provision.
    #[test]
    fn account_and_direct_need_a_named_account() {
        // Anonymous connected phone: eligible for settings, never a token.
        assert!(settings_eligible(true, LinkState::from_bits(0x1f)));
        assert!(!direct_wanted(true, true, None));
        assert!(!direct_wanted(true, true, Some("")));
        // An anonymous session has no named user.
        assert_eq!(signed_in_user(Some(&session(Some("ada"), true))), None);
        // A named account with the watch app and Direct link on.
        assert!(direct_wanted(true, true, Some("ada")));
        assert!(!direct_wanted(true, false, Some("ada")));
        assert!(!direct_wanted(false, true, Some("ada")));
    }

    #[test]
    fn this_build_platform() {
        assert_eq!(
            COMPANION_PLATFORM,
            cfg!(any(target_os = "ios", target_os = "android"))
        );
        // Host (desktop) and web builds never offer watch settings.
        #[cfg(not(any(target_os = "ios", target_os = "android")))]
        assert!(!watch_settings_available());
    }

    #[test]
    fn ineligible_users_get_defaults_not_persisted_settings() {
        assert_eq!(effective_settings(false), WatchSettings::default());
    }
}

#[cfg(test)]
mod provision_tests {
    use super::*;

    #[test]
    fn a_watch_without_its_token_gets_the_provisioning_again() {
        let mut state = DirectState {
            held: None,
            last_failure_ms: None,
            sent: None,
            sent_seq: 0,
            reissued_at_ms: None,
        };
        send_provision(None, &mut state);
        let sent = state.sent.clone().expect("first provisioning goes out");
        // Unchanged: deduplicated, so `sent` stays as it was.
        send_provision(None, &mut state);
        assert_eq!(state.sent.as_deref(), Some(sent.as_str()));
        // A hello with `direct: false` clears it, so the next tick resends.
        if let Ok(mut global) = DIRECT.lock() {
            global.sent = Some(sent.clone());
        }
        provision_needed();
        assert!(DIRECT.lock().unwrap().sent.is_none());
    }

    #[test]
    fn every_provisioning_sent_carries_a_newer_seq() {
        let mut state = DirectState {
            held: None,
            last_failure_ms: None,
            sent: None,
            sent_seq: 0,
            reissued_at_ms: None,
        };
        send_provision(None, &mut state);
        let first = state.sent_seq;
        assert!(first > 0);
        // The dedup key is the content without the seq: no resend.
        send_provision(None, &mut state);
        assert_eq!(state.sent_seq, first);
        // Asked again (hello `direct: false`, `direct_rejected`): a newer seq.
        state.sent = None;
        send_provision(None, &mut state);
        assert!(state.sent_seq > first);
    }
}
