//! Original gesture identity for press, confirmation, native queues and proxy.
//! Capture before the first yield. Never recapture a lease on release/dequeue.
use super::{EpochFence, UrlConfig, auth, station_policy_context};
use dioxus::prelude::*;
use std::sync::{
    Arc,
    atomic::{AtomicBool, Ordering},
};

#[derive(Clone)]
enum Authority {
    Ordinary(station_policy_context::Lease),
    ObservedEmergency(station_policy_context::EmergencyLease),
    LegacyEmergency,
}
/// Which authority a press captures (see [`authority_kind`]).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(in crate::telemetry_dashboard) enum AuthorityKind {
    Ordinary,
    ObservedEmergency,
    LegacyEmergency,
}

/// The authority a press captures: an observed emergency classification
/// while epoch fencing is required, the legacy emergency exception for the
/// station's `emergency` command while it is not, else an ordinary lease.
pub(in crate::telemetry_dashboard) fn authority_kind(
    required: bool,
    observed_emergency: bool,
    emergency: bool,
) -> AuthorityKind {
    if required && observed_emergency {
        AuthorityKind::ObservedEmergency
    } else if !required && emergency {
        // Existing legacy protocol only. This exception cannot survive the
        // first supported observation and never classifies a new command.
        AuthorityKind::LegacyEmergency
    } else {
        AuthorityKind::Ordinary
    }
}

#[derive(Clone)]
pub(in crate::telemetry_dashboard) struct CommandOwner {
    command: String,
    identity: auth::RequestIdentity,
    base: String,
    ws_epoch: u64,
    skip_tls: bool,
    mount: u64,
    alive: Arc<AtomicBool>,
    authority: Authority,
    epoch: Option<String>,
    control_origin: Option<String>,
    /// The id of the station's confirmation (`ActionControl::confirm`) the
    /// operator gave for this press, sent with the command.
    confirmation: Option<String>,
}
/// What [`CommandOwner::capture`] would refuse for `command` now (its checks
/// and texts, and those of its first [`CommandOwner::check`]), without
/// capturing: no policy lease is taken and no retirement advanced, so it is
/// safe while rendering. None when capture would take it. Only a hint; a
/// press still captures, and capture alone decides.
pub(in crate::telemetry_dashboard) fn capture_refusal(command: &str) -> Option<String> {
    let (control_origin_missing, observed_emergency, emergency_enabled, emergency) = {
        let policy = super::ACTION_POLICY_SIGNAL.read();
        let control_origin_missing = policy
            .controls
            .iter()
            .find(|c| c.cmd == command)
            .and_then(|c| c.control_origin.as_deref())
            .is_none_or(str::is_empty);
        let mut emergency = policy
            .controls
            .iter()
            .filter(|c| c.cmd == command && c.epoch_fence == EpochFence::EmergencyStop)
            .peekable();
        let observed = emergency.peek().is_some();
        let enabled = emergency.any(|c| c.enabled);
        let flagged = policy.command_flags(command).emergency;
        (control_origin_missing, observed, enabled, flagged)
    };
    if station_policy_context::control_origin_required() && control_origin_missing {
        return Some(
            "Control origin is unavailable; obtain current policy and create a new intent.".into(),
        );
    }
    let required = station_policy_context::epoch_fencing_required();
    let authority = match authority_kind(required, observed_emergency, emergency) {
        AuthorityKind::ObservedEmergency => station_policy_context::capture_emergency_current()
            .and_then(|_| {
                if emergency_enabled {
                    Ok(())
                } else {
                    Err("Emergency classification is no longer available.".into())
                }
            }),
        AuthorityKind::LegacyEmergency => Ok(()),
        AuthorityKind::Ordinary => station_policy_context::admission_current(),
    };
    if let Err(reason) = authority {
        return Some(reason);
    }
    auth::request_identity()
        .is_none()
        .then(|| "Authentication owner is unavailable".into())
}
impl CommandOwner {
    pub(in crate::telemetry_dashboard) fn capture(command: &str) -> Result<Self, String> {
        let required = station_policy_context::epoch_fencing_required();
        // Exact ActionPolicy producer bytes at genuine intent creation. A form
        // origin can never substitute for a control's emergency receiver tuple.
        let control_origin = super::ACTION_POLICY_SIGNAL
            .read()
            .controls
            .iter()
            .find(|c| c.cmd == command)
            .and_then(|c| c.control_origin.clone());
        if station_policy_context::control_origin_required()
            && control_origin.as_deref().is_none_or(str::is_empty)
        {
            return Err(
                "Control origin is unavailable; obtain current policy and create a new intent."
                    .into(),
            );
        }
        let observed_emergency = super::ACTION_POLICY_SIGNAL
            .read()
            .controls
            .iter()
            .any(|c| c.cmd == command && c.epoch_fence == EpochFence::EmergencyStop);
        let emergency = super::ACTION_POLICY_SIGNAL
            .read()
            .command_flags(command)
            .emergency;
        let (authority, epoch) = match authority_kind(required, observed_emergency, emergency) {
            AuthorityKind::ObservedEmergency => {
                let lease = station_policy_context::capture_emergency_current()?;
                let epoch = Some(lease.epoch().to_owned());
                (Authority::ObservedEmergency(lease), epoch)
            }
            AuthorityKind::LegacyEmergency => (Authority::LegacyEmergency, None),
            AuthorityKind::Ordinary => {
                let lease = station_policy_context::capture_current()?;
                let epoch = lease.epoch().map(str::to_owned);
                (Authority::Ordinary(lease), epoch)
            }
        };
        let owner = Self {
            command: command.to_owned(),
            identity: auth::request_identity().ok_or("Authentication owner is unavailable")?,
            base: UrlConfig::base_http(),
            ws_epoch: *super::WS_EPOCH.read(),
            skip_tls: UrlConfig::_skip_tls_verify(),
            mount: super::dashboard_gen(),
            alive: super::dashboard_alive(),
            authority,
            epoch,
            control_origin,
            confirmation: None,
        };
        owner.check()?;
        Ok(owner)
    }
    pub(in crate::telemetry_dashboard) fn check(&self) -> Result<(), String> {
        if !self.alive.load(Ordering::Acquire)
            || !Arc::ptr_eq(&self.alive, &super::dashboard_alive())
            || self.mount != super::dashboard_gen()
            || self.base != UrlConfig::base_http()
            || self.ws_epoch != *super::WS_EPOCH.read()
            || self.skip_tls != UrlConfig::_skip_tls_verify()
            || !auth::request_identity_is_current(&self.identity)
            || !auth::can_send_command(&self.command)
        {
            return Err("Command retired: original station, login or connection changed.".into());
        }
        if station_policy_context::control_origin_required()
            && self.control_origin.as_deref().is_none_or(str::is_empty)
        {
            return Err("Original control origin is missing.".into());
        }
        if let Some(original) = &self.control_origin {
            let current = super::ACTION_POLICY_SIGNAL
                .read()
                .controls
                .iter()
                .find(|c| c.cmd == self.command)
                .and_then(|c| c.control_origin.clone());
            if current.as_ref() != Some(original) {
                return Err("Original control context retired; create a new intent.".into());
            }
        }
        match &self.authority {
            Authority::Ordinary(lease) => lease.check_current(),
            Authority::ObservedEmergency(lease) => {
                lease.check_current()?;
                if station_policy_context::epoch_fencing_required()
                    && super::ACTION_POLICY_SIGNAL.read().controls.iter().any(|c| {
                        c.cmd == self.command
                            && c.epoch_fence == EpochFence::EmergencyStop
                            && c.enabled
                    })
                {
                    Ok(())
                } else {
                    Err("Emergency classification is no longer available.".into())
                }
            }
            Authority::LegacyEmergency => {
                if !station_policy_context::epoch_fencing_required() {
                    Ok(())
                } else {
                    Err("Legacy command owner retired after policy support was observed.".into())
                }
            }
        }
    }
    pub(in crate::telemetry_dashboard) fn is_emergency(&self) -> bool {
        matches!(
            self.authority,
            Authority::ObservedEmergency(_) | Authority::LegacyEmergency
        )
    }
    pub(in crate::telemetry_dashboard) fn command(&self) -> &str {
        &self.command
    }
    pub(in crate::telemetry_dashboard) fn epoch(&self) -> Option<&str> {
        self.epoch.as_deref()
    }
    pub(super) fn control_origin(&self) -> Option<&str> {
        self.control_origin.as_deref()
    }
    pub(super) fn token(&self) -> Option<&str> {
        self.identity.token()
    }
    pub(super) fn base(&self) -> &str {
        &self.base
    }
    pub(in crate::telemetry_dashboard) fn is_current(&self) -> bool {
        self.check().is_ok()
    }
    /// This press after the operator confirmed the station's dialog `id`.
    pub(in crate::telemetry_dashboard) fn with_confirmation(mut self, id: String) -> Self {
        self.confirmation = Some(id);
        self
    }
    pub(in crate::telemetry_dashboard) fn confirmation(&self) -> Option<&str> {
        self.confirmation.as_deref()
    }
    pub(super) fn wire_message(&self) -> Result<String, String> {
        self.check()?;
        let message = wire_json(
            &self.command,
            self.epoch(),
            self.control_origin(),
            self.confirmation(),
        );
        serde_json::to_string(&message).map_err(|e| e.to_string())
    }
}

/// The `/ws` command frame: `{"cmd", "policy_epoch"?, "control_origin"?,
/// "confirm"?}`; `confirm` is the id of the station's dialog the operator
/// confirmed (GroundStation `WsCommand`).
pub(super) fn wire_json(
    command: &str,
    epoch: Option<&str>,
    control_origin: Option<&str>,
    confirmation: Option<&str>,
) -> serde_json::Value {
    let mut message = serde_json::json!({"cmd":command});
    if let Some(epoch) = epoch {
        message[station_policy_context::WS_EPOCH_FIELD] = epoch.into();
    }
    if let Some(origin) = control_origin {
        message["control_origin"] = origin.into();
    }
    if let Some(id) = confirmation {
        message["confirm"] = id.into();
    }
    message
}

/// The `POST /api/command` body: the command name as a JSON string, or
/// `{"command", "confirm"}` after the operator confirmed the station's dialog.
pub(super) fn http_body(command: &str, confirmation: Option<&str>) -> serde_json::Value {
    match confirmation {
        Some(id) => serde_json::json!({"command": command, "confirm": id}),
        None => serde_json::Value::String(command.to_owned()),
    }
}

/// Input origin is presentation provenance, never server permission.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(in crate::telemetry_dashboard) enum PressOrigin {
    Pointer {
        id: i32,
        touch: bool,
        button: Option<dioxus::html::input_data::MouseButton>,
    },
    Touch {
        id: i32,
    },
    Mouse {
        button: dioxus::html::input_data::MouseButton,
    },
    Keyboard,
    Accessible,
}
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(in crate::telemetry_dashboard) enum ClickOrigin {
    Pointer,
    KeyboardOrAccessible,
    Unknown,
}
impl ClickOrigin {
    pub fn from_mouse_detail(detail: Option<i32>) -> Self {
        match detail {
            Some(0) => Self::KeyboardOrAccessible,
            Some(_) => Self::Pointer,
            None => Self::Unknown,
        }
    }
}
/// No eviction: forgetting an old keyboard source would let its late click
/// become a fresh accessibility activation after a different control replaced it.
#[derive(Default)]
pub(in crate::telemetry_dashboard) struct KeyboardSources {
    sources: std::collections::BTreeSet<String>,
    overflow: bool,
}
impl KeyboardSources {
    pub fn remember(&mut self, source: &str) {
        if self.sources.contains(source) {
            return;
        }
        if self.sources.len() >= 64 || source.len() > 256 {
            self.overflow = true;
        } else {
            self.sources.insert(source.into());
        }
    }
    pub fn blocks_uncorrelated(&self, source: &str) -> bool {
        self.overflow || self.sources.contains(source)
    }
}
#[derive(Clone)]
pub(in crate::telemetry_dashboard) struct PendingCommandPress {
    pub source: String,
    pub command: String,
    pub started_ms: f64,
    pub owner: Option<CommandOwner>,
    pub origin: PressOrigin,
    pub proxy: bool,
    pub consumed: bool,
    pub terminal_seen: bool,
}

#[derive(Clone)]
pub(in crate::telemetry_dashboard) struct QueuedCommand {
    pub owner: CommandOwner,
    pub wire: String,
}
impl QueuedCommand {
    pub(in crate::telemetry_dashboard) fn capture(owner: CommandOwner) -> Result<Self, String> {
        let wire = owner.wire_message()?;
        Ok(Self { owner, wire })
    }
}

/// Primary proxy uses the original gesture owner, including an emergency's
/// original optional epoch. The backend alone classifies emergency authority.
pub(in crate::telemetry_dashboard) async fn post_primary(
    owner: &CommandOwner,
) -> Result<auth::CommandProxyStatus, String> {
    let reply = post_command(owner).await.map_err(PostFailure::into_text)?;
    // A local station acknowledges the command itself; nothing is sent.
    if reply.local || !(200..300).contains(&reply.status) {
        let text: String = reply.text.chars().take(200).collect();
        return Err(format!("HTTP {}: {text}", reply.status));
    }
    serde_json::from_str(&reply.text).map_err(|e| e.to_string())
}

/// The station's answer to one `POST /api/command`.
pub(in crate::telemetry_dashboard) struct CommandReply {
    pub status: u16,
    pub text: String,
    /// Answered by a local station (demo, replay) inside the app.
    pub local: bool,
}
impl CommandReply {
    pub(in crate::telemetry_dashboard) fn excerpt(&self, max: usize) -> String {
        self.text.trim().chars().take(max).collect()
    }
}

/// Why `POST /api/command` brought no answer.
#[derive(Debug, PartialEq, Eq)]
pub(in crate::telemetry_dashboard) enum PostFailure {
    /// Nothing left this device: the press was refused here (the reason).
    NotSent(String),
    /// Nothing left this device: no connection (TCP or TLS) could be made.
    /// Native only: the browser does not tell.
    #[cfg_attr(target_arch = "wasm32", allow(dead_code))]
    NoConnection(String),
    /// It may have reached the station: the answer is missing.
    Unknown(String),
    /// The station, login or connection of the press changed while the
    /// request was out: its answer, if any, is not used.
    Retired(String),
    /// No answer in the browser's 15 s.
    /// Browser only: native requests report a missing answer as `Unknown`.
    #[cfg_attr(not(target_arch = "wasm32"), allow(dead_code))]
    TimedOut,
}
impl PostFailure {
    /// The RRLS proxy's texts, unchanged.
    fn into_text(self) -> String {
        match self {
            Self::NotSent(text)
            | Self::NoConnection(text)
            | Self::Unknown(text)
            | Self::Retired(text) => text,
            Self::TimedOut => "Primary command request timed out".into(),
        }
    }
}

/// One `POST /api/command` for this press, with its session token and
/// fencing headers. Sent once: no retry here.
pub(in crate::telemetry_dashboard) async fn post_command(
    owner: &CommandOwner,
) -> Result<CommandReply, PostFailure> {
    use PostFailure::{NotSent, Retired, Unknown};
    owner.check().map_err(NotSent)?;
    let base = if owner.base().is_empty() {
        #[cfg(not(target_arch = "wasm32"))]
        {
            "http://localhost:3000".to_owned()
        }
        #[cfg(target_arch = "wasm32")]
        {
            web_sys::window()
                .ok_or(NotSent("Window unavailable".into()))?
                .location()
                .origin()
                .map_err(|_| NotSent("Origin unavailable".into()))?
        }
    } else {
        owner.base().trim_end_matches('/').to_owned()
    };
    let body = serde_json::to_string(&http_body(owner.command(), owner.confirmation()))
        .map_err(|e| NotSent(e.to_string()))?;
    if let Some(reply) = super::station_link::request("POST", "/api/command", Some(body.as_bytes()))
    {
        return Ok(CommandReply {
            status: reply.status,
            text: reply.text(),
            local: true,
        });
    }
    let retired = || Retired("Original command owner retired".into());
    #[cfg(not(target_arch = "wasm32"))]
    let (status, text) = {
        let client = auth::build_native_http_client(
            owner.skip_tls,
            std::time::Duration::from_secs(8),
            std::time::Duration::from_secs(8),
        )
        .map_err(NotSent)?;
        let mut request = client
            .post(format!("{base}/api/command"))
            .header("Content-Type", "application/json")
            .body(body);
        if let Some(token) = owner.token() {
            request = request.bearer_auth(token);
        }
        if let Some(epoch) = owner.epoch() {
            request = request.header(station_policy_context::HTTP_EPOCH_HEADER, epoch);
        }
        if let Some(origin) = owner.control_origin() {
            request = request.header("X-Station-Control-Origin", origin);
        }
        owner.check().map_err(NotSent)?;
        let response = super::native_session::await_owned(request.send(), || owner.is_current())
            .await
            .ok_or_else(retired)?
            // A connect error (TCP or TLS) sent no request.
            .map_err(|e| {
                if e.is_connect() {
                    PostFailure::NoConnection(e.to_string())
                } else {
                    Unknown(e.to_string())
                }
            })?;
        let status = response.status().as_u16();
        let text = super::native_session::await_owned(response.text(), || owner.is_current())
            .await
            .ok_or_else(retired)?
            .map_err(|e| Unknown(e.to_string()))?;
        (status, text)
    };
    #[cfg(target_arch = "wasm32")]
    let (status, text) = {
        let controller = web_sys::AbortController::new()
            .map_err(|_| NotSent("Cancellation unavailable".into()))?;
        let _cancel = super::HttpAbortOnDrop(controller.clone());
        let signal = controller.signal();
        let mut request = gloo_net::http::Request::post(&format!("{base}/api/command"))
            .abort_signal(Some(&signal))
            .redirect(web_sys::RequestRedirect::Error)
            .header("Content-Type", "application/json");
        if let Some(token) = owner.token() {
            request = request.header("Authorization", &format!("Bearer {token}"));
        }
        if let Some(epoch) = owner.epoch() {
            request = request.header(station_policy_context::HTTP_EPOCH_HEADER, epoch);
        }
        if let Some(origin) = owner.control_origin() {
            request = request.header("X-Station-Control-Origin", origin);
        }
        let request = request.body(body).map_err(|e| NotSent(e.to_string()))?;
        owner.check().map_err(NotSent)?;
        // The browser does not say whether a failed fetch left: unknown.
        let fetch = async {
            let response = request.send().await.map_err(|e| e.to_string())?;
            let status = response.status();
            let text = response.text().await.map_err(|e| e.to_string())?;
            Ok::<_, String>((status, text))
        };
        let bounded = futures_util::future::select(
            Box::pin(fetch),
            Box::pin(gloo_timers::future::TimeoutFuture::new(15_000)),
        );
        match super::native_session::await_owned(bounded, || owner.is_current())
            .await
            .ok_or_else(retired)?
        {
            futures_util::future::Either::Left((result, _)) => result.map_err(Unknown)?,
            futures_util::future::Either::Right(_) => {
                return Err(PostFailure::TimedOut);
            }
        }
    };
    owner.check().map_err(Retired)?;
    Ok(CommandReply {
        status,
        text,
        local: false,
    })
}

#[cfg(test)]
mod confirmation_payload_tests {
    use super::*;

    #[test]
    fn a_confirmed_press_carries_the_station_id_on_both_routes() {
        let plain = wire_json("Nitrogen", Some("e1"), Some("o1"), None);
        assert_eq!(
            plain,
            serde_json::json!({"cmd":"Nitrogen","policy_epoch":"e1","control_origin":"o1"})
        );
        assert!(plain.get("confirm").is_none());
        assert_eq!(
            wire_json("Nitrogen", None, None, Some("hold_open")),
            serde_json::json!({"cmd":"Nitrogen","confirm":"hold_open"})
        );
        assert_eq!(http_body("Dump", None), serde_json::json!("Dump"));
        assert_eq!(
            http_body("Nitrous", Some("hold_open")),
            serde_json::json!({"command":"Nitrous","confirm":"hold_open"})
        );
    }
}

#[cfg(all(test, not(target_arch = "wasm32")))]
#[path = "station_policy_transport_tests.rs"]
mod transport_tests;
#[cfg(all(test, not(target_arch = "wasm32")))]
pub(in crate::telemetry_dashboard) fn isolated_test_child(module: &str, name: &str) -> bool {
    transport_tests::child(module, name)
}
#[cfg(all(test, not(target_arch = "wasm32")))]
pub(super) fn legacy_test_dom(base: &str) -> VirtualDom {
    transport_tests::dom(base)
}
