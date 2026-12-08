//! One auth-owned mode observer survives ordinary admission/epoch retirement.
use super::{recording_download::ExportOwner, station_mode_contract::Snapshot};
use dioxus::prelude::*;
use std::{
    rc::Rc,
    sync::{
        Arc,
        atomic::{AtomicBool, Ordering},
    },
};
#[derive(Clone)]
pub(in crate::telemetry_dashboard) struct Observation {
    pub value: Snapshot,
    pub received: f64,
    pub owner: Rc<ExportOwner>,
    pub verified: bool,
}
impl Observation {
    pub fn current(&self, now: f64) -> bool {
        super::station_policy_context::observation_is_current(
            &self.value,
            self.received,
            now,
            self.verified,
            self.verified && self.owner.is_current(),
        )
    }
}
pub(in crate::telemetry_dashboard) static OBSERVED: GlobalSignal<Option<Observation>> =
    Signal::global(|| None);
pub(super) static CLOCK: GlobalSignal<f64> = Signal::global(|| 0.);
pub(super) static VIEW_KEY: GlobalSignal<String> = Signal::global(|| "mode-unknown:legacy".into());
pub(super) static ERROR: GlobalSignal<String> = Signal::global(String::new);
pub(in crate::telemetry_dashboard) static REFRESH: GlobalSignal<u64> = Signal::global(|| 0);
// Deliberately retain the ORIGINAL owner through ordinary closure and unavailable
// mode probes. A new account cannot acquire this proof from the same epoch text.
static APPLIED_OWNER: GlobalSignal<
    Option<(super::station_policy_context::AppliedStamp, Rc<ExportOwner>)>,
> = Signal::global(|| None);
pub(super) fn applied_owner_current(stamp: &super::station_policy_context::AppliedStamp) -> bool {
    APPLIED_OWNER
        .peek()
        .as_ref()
        .is_some_and(|(original, owner)| original == stamp && owner.is_current())
}
fn retire_applied_owner_if_needed() {
    // A new UI runtime may have no local Rc proof while process-static Context
    // still retains an old installed stamp. Never attach a new owner to that old
    // token: retire its generation before accepting a fresh observation.
    let retired = APPLIED_OWNER.peek().as_ref().map_or_else(
        || super::station_policy_context::applied_stamp().is_some(),
        |(_, owner)| !owner.is_current(),
    );
    if retired {
        *APPLIED_OWNER.write() = None;
        super::station_policy_context::retire_applied_owner();
    }
}
pub(in crate::telemetry_dashboard) fn owner(
    alive: Arc<AtomicBool>,
) -> Result<Rc<ExportOwner>, String> {
    ExportOwner::capture_observer_selected(move || alive.load(Ordering::Acquire))
}
/// View-only key. Retirement is enforced by the independent irreversible lease
/// generation; remounting drafts cannot resurrect an old operation.
pub(in crate::telemetry_dashboard) fn view_key() -> String {
    VIEW_KEY.read().clone()
}
/// The connection a view's request owners were captured on (socket epoch and
/// disconnect count; the first connect after load changes neither).
fn connection_generation() -> String {
    let disconnects = super::FRONTEND_NETWORK_METRICS_STATE
        .lock()
        .map(|metrics| metrics.ws_disconnects_total)
        .unwrap_or(u64::MAX);
    format!("{}:{disconnects}", *super::WS_EPOCH.peek())
}
/// `view_key` plus the connection. Operational views (Actions, Checklists,
/// the dashboard GSE panel) remount after a reconnect so their controls get
/// fresh request owners; otherwise every control whose captured owner retired
/// with the old connection did nothing until the page was reopened. Settings
/// and calibration keep `view_key` and their explicit Reload instead, so an
/// unsaved draft is never discarded by a reconnect.
pub(in crate::telemetry_dashboard) fn connection_view_key() -> String {
    let _connected = *super::WS_CONNECTED_SIGNAL.read();
    format!("{}|{}", view_key(), connection_generation())
}
fn key_for(observed: &Option<Observation>, now: f64) -> String {
    observed.as_ref().map_or_else(
        || {
            format!(
                "mode-unknown:{}",
                super::station_policy_context::view_generation()
            )
        },
        |o| {
            serde_json::to_string(&(
                &o.value.backend_instance,
                &o.value.authority_id,
                &o.value.principal_context,
                &o.value.policy_epoch,
                o.value.admissions_open,
                o.current(now),
                super::station_policy_context::view_generation(),
            ))
            .unwrap_or_else(|_| "mode-unavailable".into())
        },
    )
}

fn publish_view_key(now: f64) {
    let next = key_for(&OBSERVED.peek(), now);
    if *VIEW_KEY.peek() != next {
        *VIEW_KEY.write() = next;
    }
}

/// Admit an actual owned mode-GET completion on the UI runtime. Native fixtures
/// exercise this same production path after real loopback transport; no trusted
/// seal setter bypasses original auth/request-ticket or before-banner clearing.
/// The return value means "completion handled", never "mode applied".
pub(in crate::telemetry_dashboard) fn admit_owned_response(
    origin: &str,
    captured: Rc<ExportOwner>,
    ticket: &super::station_policy_context::ObservationTicket,
    started: f64,
    result: Result<serde_json::Value, String>,
) -> bool {
    if !captured.is_current()
        || captured.base() != origin
        || !super::station_policy_context::observation_current(ticket, origin)
    {
        return false;
    }
    // An authenticated literal support declaration can only
    // tighten the fallback floor, even when other fields fail
    // schema validation. Stale-owner replies never reach this.
    if let Ok(raw) = &result
        && raw["epoch_fencing_supported"].as_bool() == Some(true)
    {
        let _ =
            super::station_policy_context::declare_supported(origin, raw["authority_id"].as_str());
    }
    if let Ok(raw) = &result
        && raw["control_origin_required"].as_bool() == Some(true)
    {
        let _ = super::station_policy_context::declare_control_origin_required(
            origin,
            raw["authority_id"].as_str(),
        );
    }
    // The display clock moves to this completion before the observation is
    // shown: `received` (taken when the request started) must never be newer
    // than the `now` the banner and Settings judge it with, or every refresh
    // would draw one frame as expired until the next tick.
    advance_clock(super::monotonic_now_ms());
    match result.and_then(Snapshot::decode) {
        Ok(value) => {
            retire_applied_owner_if_needed();
            let now = super::monotonic_now_ms();
            let published =
                super::station_policy_context::publish(origin, value.clone(), started, now);
            if let Err(error) = published {
                super::synchronize_mode_ingress_context();
                if let Some(previous) = OBSERVED.write().as_mut() {
                    previous.verified = false;
                }
                *ERROR.write() = error;
            } else {
                if value.authority_current
                    && value.fresh(started, now)
                    && value.epoch_fencing_supported
                    && value.policy_epoch.is_some()
                    && value.current.is_some()
                    && let Some(stamp) = super::station_policy_context::applied_stamp()
                {
                    let retained = APPLIED_OWNER
                        .peek()
                        .as_ref()
                        .is_some_and(|(original, owner)| *original == stamp && owner.is_current());
                    if !retained {
                        *APPLIED_OWNER.write() = Some((stamp, captured.clone()));
                    }
                }
                // Clear/fence current live facts BEFORE displaying the
                // newly installed mode. Hook owns actual queue/reducer reset.
                super::synchronize_mode_ingress_context();
                *OBSERVED.write() = Some(Observation {
                    value,
                    received: started,
                    owner: captured,
                    verified: true,
                });
                *ERROR.write() = String::new();
            }
        }
        Err(error) => {
            let _ = super::station_policy_context::unavailable(origin);
            super::synchronize_mode_ingress_context();
            if let Some(previous) = OBSERVED.write().as_mut() {
                previous.verified = false;
            }
            *ERROR.write() = error;
        }
    }
    publish_view_key(super::monotonic_now_ms());
    true
}

/// Moves the display clock forward to `now` (never back).
fn advance_clock(now: f64) {
    if *CLOCK.peek() < now {
        *CLOCK.write() = now;
    }
}

/// Whether the banner and the Settings line show the observed mode as current
/// (`None` with no observation): the observation judged at the display clock.
#[cfg(test)]
pub(in crate::telemetry_dashboard) fn displayed_current() -> Option<bool> {
    let now = *CLOCK.peek();
    OBSERVED.peek().as_ref().map(|o| o.current(now))
}

const MODES_PATH: &str = "/api/station-modes";

/// One mode read, captured before its request: who asked, where, when, and
/// the observation revision its answer must still match.
pub(in crate::telemetry_dashboard) struct Round {
    origin: String,
    owner: Rc<ExportOwner>,
    ticket: super::station_policy_context::ObservationTicket,
    started: f64,
}

impl Round {
    /// Captures a read, or `None` when there is nothing to ask: no current
    /// owner, or the pushed status is only a local stand-in (reconnecting, a
    /// silent socket, no first update). A skipped read changes nothing; the
    /// last observation simply ages toward its `valid_for_ms`.
    pub(in crate::telemetry_dashboard) fn begin(alive: Arc<AtomicBool>) -> Option<Self> {
        if super::status_push::awaiting(MODES_PATH) {
            return None;
        }
        // Fresh observer auth owner per request, captured before its future.
        // Neither an epoch change nor a retired ordinary Settings draft owns it.
        let owner = owner(alive).ok()?;
        let origin = super::UrlConfig::base_http();
        let started = super::monotonic_now_ms();
        let ticket = super::station_policy_context::observation_ticket(&origin).ok()?;
        Some(Self {
            origin,
            owner,
            ticket,
            started,
        })
    }
    /// The request, bound to this round's owner before any yield.
    pub(in crate::telemetry_dashboard) fn request(
        &self,
    ) -> impl std::future::Future<Output = Result<serde_json::Value, String>> + 'static + use<>
    {
        super::station_mode_transport::capabilities(Ok(self.owner.clone()))
    }
    /// Admits the answer. A stale completion writes nothing, including no
    /// invalidation.
    pub(in crate::telemetry_dashboard) fn finish(self, result: Result<serde_json::Value, String>) {
        admit_owned_response(&self.origin, self.owner, &self.ticket, self.started, result);
    }
}

/// One 100 ms tick: policy expiry, ingress fences, the display clock and
/// retirement of an observation whose owner ended.
pub(in crate::telemetry_dashboard) fn tick(now: f64) {
    retire_applied_owner_if_needed();
    let _ = super::station_policy_context::tick(now);
    super::synchronize_mode_ingress_context();
    // CLOCK only redraws the mode banner and notices; a hidden page
    // skips that and catches up on its first visible tick.
    if super::dashboard_page_visible() {
        advance_clock(now);
    }
    // Retire accepted display based on current ownership, independently of
    // any late response. Retain same-owner expired observations as last known.
    let retired = OBSERVED
        .peek()
        .as_ref()
        .is_some_and(|o| !o.owner.is_current());
    if retired {
        *OBSERVED.write() = None;
    }
    publish_view_key(now);
}

thread_local! {
    /// The poll loop's waker while it waits for a refresh request.
    static REFRESH_WAKER: std::cell::RefCell<Option<std::task::Waker>> = const { std::cell::RefCell::new(None) };
}

/// Resolves once `REFRESH` differs from `seen`; the observer's effect wakes it.
async fn refresh_requested(seen: u64) {
    std::future::poll_fn(|cx| {
        if *REFRESH.peek() != seen {
            return std::task::Poll::Ready(());
        }
        REFRESH_WAKER.with(|waker| *waker.borrow_mut() = Some(cx.waker().clone()));
        std::task::Poll::Pending
    })
    .await
}

#[component]
pub(in crate::telemetry_dashboard) fn StationModeObserver() -> Element {
    let alive = super::recording_download::use_export_lifetime();
    use_effect(|| {
        let _requested = *REFRESH.read();
        if let Some(waker) = REFRESH_WAKER.with(|waker| waker.borrow_mut().take()) {
            waker.wake();
        }
    });
    let poll_alive = alive.clone();
    use_future(move || {
        let alive = poll_alive.clone();
        async move {
            loop {
                if !alive.load(Ordering::Acquire) {
                    return;
                }
                if let Some(round) = Round::begin(alive.clone()) {
                    let result = round.request().await;
                    if !alive.load(Ordering::Acquire) {
                        return;
                    }
                    round.finish(result);
                }
                // The next poll in 2 s, or at once on a refresh request
                // (one timer instead of twenty 100 ms checks).
                let refresh = *REFRESH.peek();
                if super::status_push::pushed(MODES_PATH) {
                    // Pushed over /ws: the station sends the new status on
                    // change (a mode switch samples it at once).
                    futures_util::future::select(
                        Box::pin(super::status_push::wait(MODES_PATH, 2_000)),
                        Box::pin(refresh_requested(refresh)),
                    )
                    .await;
                    continue;
                }
                let pause = Box::pin(async {
                    #[cfg(target_arch = "wasm32")]
                    gloo_timers::future::TimeoutFuture::new(2_000).await;
                    #[cfg(not(target_arch = "wasm32"))]
                    tokio::time::sleep(std::time::Duration::from_millis(2_000)).await;
                });
                futures_util::future::select(pause, Box::pin(refresh_requested(refresh))).await;
            }
        }
    });
    use_future(move || {
        let alive = alive.clone();
        async move {
            loop {
                if !alive.load(Ordering::Acquire) {
                    return;
                }
                tick(super::monotonic_now_ms());
                #[cfg(target_arch = "wasm32")]
                gloo_timers::future::TimeoutFuture::new(100).await;
                #[cfg(not(target_arch = "wasm32"))]
                tokio::time::sleep(std::time::Duration::from_millis(100)).await;
            }
        }
    });
    let current = OBSERVED.read().clone();
    let now = *CLOCK.read();
    let firmware_sim_reported = current
        .as_ref()
        .is_some_and(|o| o.value.current.as_ref().is_some_and(|c| c.firmware_sim));
    let simulation_reported = current
        .as_ref()
        .is_some_and(|o| o.value.current.as_ref().is_some_and(|c| c.simulation));
    let unknown_execution = current
        .as_ref()
        .map_or_else(super::station_policy_context::epoch_fencing_required, |o| {
            o.value.current.is_none() || !o.current(now)
        });
    rsx! {
        if firmware_sim_reported {
            div {role:"status",class:"gs26-firmware-sim-domain",style:"padding:8px 12px;background:#5a1010;color:#ffe3e3;font:inherit;font-weight:700;",
                "SIMULATED FIRMWARE — every board is its real firmware running on this machine with a simulated plant and flight. No physical links or outputs. "
                "{current.as_ref().and_then(|o| o.value.current.as_ref()).map_or(\"\", |c| c.label.as_str())}"
            }
        } else if simulation_reported {
            if let Some(o) = current {
                div {role:"status",class:"gs26-simulation-domain",style:"padding:8px 12px;background:#503b12;color:#fff2c6;font:inherit;",
                    if o.current(now) {"SIMULATION — backend-reported simulated telemetry and actions. "}
                    else {"Last reported SIMULATION; current execution domain is unverified. "}
                    "{o.value.current.as_ref().map_or(\"Unknown\",|c|c.output_domain.as_str())}"
                }
            }
        } else if unknown_execution {
            div {role:"status",class:"gs26-execution-domain-unverified",style:"padding:8px 12px;background:#503b12;color:#fff2c6;font:inherit;",
                "Execution domain is unverified. No hardware domain is assumed; last-known data does not establish the current output domain."
            }
        }
    }
}
