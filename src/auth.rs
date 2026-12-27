use crate::debug_log;
use base64::Engine;
use base64::engine::general_purpose::{STANDARD as B64, URL_SAFE_NO_PAD};
use hmac::{Hmac, KeyInit, Mac};
use once_cell::sync::Lazy;
use pbkdf2::pbkdf2_hmac_array;
use serde::{Deserialize, Serialize};
use sha2::Sha256;
use std::sync::Mutex;

#[cfg(not(target_arch = "wasm32"))]
const AUTH_HTTP_TIMEOUT: std::time::Duration = std::time::Duration::from_secs(8);

#[path = "auth_request_identity.rs"]
mod request_identity;
pub(crate) use request_identity::Identity as RequestIdentity;

mod session_types;
pub use session_types::*;
mod permissions;
pub use permissions::*;
mod session;
pub use session::*;
mod requests;
use requests::*;
mod storage;
use storage::*;

static REQUEST_REVISION: request_identity::Revision = request_identity::Revision::new();

static LOGIN_GENERATION: request_identity::Revision = request_identity::Revision::new();
static LOGIN_ATTEMPTS: request_identity::Revision = request_identity::Revision::new();
static SESSION_REFRESHES: request_identity::Revision = request_identity::Revision::new();

/// A nonsecret epoch for the active station login, stable across grant refreshes.
pub(crate) fn login_generation() -> u64 {
    LOGIN_GENERATION.value()
}

/// Changes whenever the signed-in account does (sign-in as another account,
/// sign-out, expiry), but not when the same account's session is renewed.
static ACCOUNT_EPOCH: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);

/// A nonsecret epoch for the signed-in account, stable across renewals of
/// the same account's session (unlike `login_generation`).
pub(crate) fn account_epoch() -> u64 {
    ACCOUNT_EPOCH.load(std::sync::atomic::Ordering::SeqCst)
}

fn account_left() {
    ACCOUNT_EPOCH.fetch_add(1, std::sync::atomic::Ordering::SeqCst);
}

static CURRENT_SESSION: Lazy<Mutex<Option<StoredAuthSession>>> = Lazy::new(|| Mutex::new(None));
static CURRENT_STATUS: Lazy<Mutex<SessionStatus>> =
    Lazy::new(|| Mutex::new(SessionStatus::default()));
static CURRENT_HOST_SCOPE: Lazy<Mutex<Option<String>>> = Lazy::new(|| Mutex::new(None));
#[cfg_attr(not(target_arch = "wasm32"), allow(dead_code))]
const AUTH_STORAGE_KEY: &str = "auth_session_v1";
const AUTH_STORAGE_LIMIT: usize = 20;

/// Every permission flag is declared once; `Permissions::all()` and
/// `PERMISSION_NAMES` are generated from the same list, so an administrator
/// session can never be shown as missing a flag added later.
macro_rules! permission_set {
    ($($field:ident),+ $(,)?) => {
        #[derive(Debug, Clone, Copy, Serialize, Deserialize, Default, PartialEq, Eq)]
        pub struct Permissions {
            $(#[serde(default)] pub $field: bool,)+
            /// An optional FlightForge grant. Older stations omit it.
            #[serde(default, skip_serializing_if = "Option::is_none")]
            pub run_simulations: Option<bool>,
        }
        impl Permissions {
            /// Every permission granted: what an application administrator holds.
            pub const fn all() -> Self {
                Self { $($field: true,)+ run_simulations: None }
            }
        }
        #[cfg_attr(not(test), allow(dead_code))]
        pub const PERMISSION_NAMES: &[&str] = &[$(stringify!($field),)+];
    };
}
permission_set! {
    view_data,
    send_commands,
    set_system_time,
    voice_transmit,
    camera_publish,
    sign_checklists,
    upload_board_data,
    simulator_settings,
}

pub fn init_from_storage(base: &str) {
    restore_for_host(host_scope_for_base(base), read_storage_session);
}

fn restore_for_host(host_scope: String, read: impl FnOnce(&str) -> Option<StoredAuthSession>) {
    // A concurrent caller for the same host can also complete its restore.
    // All accesses to the pending revision are under CURRENT_SESSION.
    use std::sync::atomic::{AtomicU64, Ordering};
    static PENDING: AtomicU64 = AtomicU64::new(0);
    // Select the host before persistence can block. An older restore must
    // never switch back, even when the user returns to the original address.
    let selected = {
        let Ok(mut slot) = CURRENT_SESSION.lock() else {
            return;
        };
        let Ok(mut host) = CURRENT_HOST_SCOPE.lock() else {
            return;
        };
        if host.as_ref() == Some(&host_scope) {
            if PENDING.load(Ordering::Relaxed) != REQUEST_REVISION.value() {
                return;
            }
        } else {
            let Ok(mut status) = CURRENT_STATUS.lock() else {
                return;
            };
            REQUEST_REVISION.invalidate();
            LOGIN_GENERATION.invalidate();
            *slot = None;
            *status = SessionStatus::default();
            *host = Some(host_scope.clone());
            PENDING.store(REQUEST_REVISION.value(), Ordering::Relaxed);
        }
        REQUEST_REVISION.value()
    };
    // The native sidecar lock and all storage access are outside auth locks.
    let restored = if host_scope == crate::telemetry_dashboard::station_link::LOCAL_BASE {
        None
    } else {
        read(&host_scope)
    };
    let Ok(mut slot) = CURRENT_SESSION.lock() else {
        return;
    };
    if selected == u64::MAX
        || selected != REQUEST_REVISION.value()
        || PENDING.load(Ordering::Relaxed) != selected
    {
        return;
    }
    PENDING.store(0, Ordering::Relaxed);
    let Some(restored) = restored else { return };
    let Ok(mut status) = CURRENT_STATUS.lock() else {
        return;
    };
    REQUEST_REVISION.invalidate();
    if restored.session.authenticated && !restored.session.anonymous {
        LOGIN_GENERATION.invalidate();
    }
    *status = restored.session.clone();
    *slot = Some(restored);
}

#[cfg(test)]
mod media_permission_tests {
    use super::*;
    #[test]
    fn publishing_voice_and_management_are_independent() {
        let mut status = SessionStatus {
            authenticated: true,
            permissions: Permissions {
                view_data: true,
                ..Default::default()
            },
            ..Default::default()
        };
        assert!(!camera_permission(&status));
        assert!(!voice_permission(&status));
        status.roles = vec!["stream_master".into()];
        assert!(!camera_permission(&status));
        assert!(!voice_permission(&status));
        status.roles.clear();
        status.permissions.camera_publish = true;
        assert!(camera_permission(&status));
        assert!(!voice_permission(&status));
        status.permissions.voice_transmit = true;
        assert!(voice_permission(&status));
        status.anonymous = true;
        assert!(!voice_permission(&status));
        assert!(!camera_permission(&status));
    }
}

#[cfg(test)]
mod recovery_command_permissions {
    use super::*;
    #[test]
    fn recovery_admin_cannot_run_live_outputs() {
        let mut status = SessionStatus {
            roles: vec!["admin".into()],
            station_role: Some("rrls".into()),
            ..SessionStatus::default()
        };
        for cmd in [
            "Pilot",
            "Nitrogen",
            "NitrogenClose",
            "NitrousClose",
            "DeployChutes",
            "ResetFlightState",
            "ResetTClock",
        ] {
            assert!(!can_send_command_for_status(&status, cmd), "{cmd}");
        }
        status.station_role = Some("primary".into());
        assert!(can_send_command_for_status(&status, "Pilot"));
    }
}

#[cfg(test)]
mod primary_proxy_permissions {
    use super::*;
    #[test]
    fn rrls_abort_needs_the_operators_permission_but_no_primary() {
        let mut status = SessionStatus {
            station_role: Some("rrls".into()),
            permissions: Permissions {
                send_commands: true,
                ..Default::default()
            },
            ..Default::default()
        };
        // No status, not paired, no link: ABORT only.
        for proxy in [None, Some(CommandProxyStatus::default())] {
            status.command_proxy = proxy;
            assert!(can_send_command_for_status(&status, "Abort"));
            for cmd in ["Dump", "Launch", "Pilot", "NitrogenClose"] {
                assert!(!can_send_command_for_status(&status, cmd), "{cmd}");
            }
        }
        status.allowed_commands = vec!["Dump".into()];
        assert!(!can_send_command_for_status(&status, "Abort"));
        status.allowed_commands = vec!["Abort".into()];
        assert!(can_send_command_for_status(&status, "Abort"));
        status.permissions.send_commands = false;
        assert!(!can_send_command_for_status(&status, "Abort"));
    }
    #[test]
    fn signed_catalog_does_not_bypass_local_permission_or_availability() {
        let mut status = SessionStatus {
            station_role: Some("rrls".into()),
            permissions: Permissions {
                send_commands: true,
                ..Default::default()
            },
            allowed_commands: vec!["Pilot".into()],
            command_proxy: Some(CommandProxyStatus {
                supported: true,
                paired: true,
                connected: true,
                available: true,
                supported_commands: vec!["Pilot".into(), "Launch".into()],
                ..Default::default()
            }),
            ..Default::default()
        };
        assert!(can_send_command_for_status(&status, "Pilot"));
        assert!(!can_send_command_for_status(&status, "Launch"));
        assert!(!can_send_command_for_status(&status, "ResetFlightState"));
        status.command_proxy.as_mut().unwrap().available = false;
        assert!(!can_send_command_for_status(&status, "Pilot"));
        status.roles = vec!["admin".into()];
        assert!(!can_send_command_for_status(&status, "Pilot"));
        status.command_proxy = None;
        assert!(!can_send_command_for_status(&status, "Pilot"));
        assert!(can_send_command_for_status(&status, "RadioModemCheck"));
    }
    #[test]
    fn rrls_takeover_sends_only_listed_av_bay_commands_itself() {
        // Primary out of range: no proxy available, but the RRLS holds a takeover.
        let mut status = SessionStatus {
            station_role: Some("rrls".into()),
            roles: vec!["admin".into()],
            command_proxy: Some(CommandProxyStatus {
                supported: true,
                paired: true,
                takeover: true,
                takeover_commands: vec!["DeployParachute".into()],
                ..Default::default()
            }),
            ..Default::default()
        };
        assert!(!command_uses_primary_proxy(&status, "DeployParachute"));
        assert!(can_send_command_for_status(&status, "DeployParachute"));
        // Fill and launch controls still need the primary.
        assert!(command_uses_primary_proxy(&status, "Nitrous"));
        assert!(!can_send_command_for_status(&status, "Nitrous"));
        status.command_proxy.as_mut().unwrap().takeover = false;
        assert!(command_uses_primary_proxy(&status, "DeployParachute"));
        assert!(!can_send_command_for_status(&status, "DeployParachute"));
    }
    #[test]
    fn legacy_session_without_proxy_does_not_gain_hardware_authority() {
        let status: SessionStatus =
            serde_json::from_value(serde_json::json!({"station_role":"rrls","roles":["admin"]}))
                .unwrap();
        assert!(status.command_proxy.is_none());
        assert!(!can_send_command_for_status(&status, "Launch"));
        assert!(!command_uses_primary_proxy(&status, "ResetTClock"));
    }
}

#[cfg(test)]
mod admin_authority_tests;

#[cfg(test)]
mod backend_contract_tests;
