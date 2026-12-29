//! Current session and status, and what it permits.
use super::*;

pub fn current_session() -> Option<StoredAuthSession> {
    CURRENT_SESSION.lock().ok().and_then(|slot| slot.clone())
}

pub fn current_token() -> Option<String> {
    current_session().map(|session| session.token)
}

/// Capture a credential/revision pair under its actual mutation owner.
pub(crate) fn request_identity() -> Option<RequestIdentity> {
    let session = CURRENT_SESSION.lock().ok()?;
    REQUEST_REVISION.capture(session.as_ref().map(|session| session.token.clone()))
}

pub(crate) fn request_identity_is_current(identity: &RequestIdentity) -> bool {
    let Ok(session) = CURRENT_SESSION.lock() else {
        return false;
    };
    REQUEST_REVISION.matches(
        identity,
        session.as_ref().map(|session| session.token.as_str()),
    )
}

pub(crate) fn authority_changed(before: &SessionStatus, after: &SessionStatus) -> bool {
    before.authenticated != after.authenticated
        || before.anonymous != after.anonymous
        || before.username != after.username
        || before.roles != after.roles
        || before.permissions != after.permissions
        || before.session_type != after.session_type
        || before.expires_at_ms != after.expires_at_ms
        || before.station_role != after.station_role
        || before.allowed_commands != after.allowed_commands
        || before.can_view_calibration != after.can_view_calibration
        || before.can_edit_calibration != after.can_edit_calibration
        || before.can_edit_simulator_settings != after.can_edit_simulator_settings
}

impl SessionStatus {
    pub(super) fn signed_in_admin(&self) -> bool {
        self.authenticated && !self.anonymous && self.roles.iter().any(|role| role == "admin")
    }
    /// A signed-in administrator always holds every permission, whatever an
    /// older backend or a saved session reported. Station-level admission
    /// (such as the RRLS primary proxy) is still checked separately.
    pub fn with_role_authority(mut self) -> Self {
        if self.signed_in_admin() {
            // The optional worker grant comes from this station's session.
            self.permissions = Permissions {
                run_simulations: self.permissions.run_simulations,
                ..Permissions::all()
            };
            self.allowed_commands.clear();
            self.can_view_calibration = Some(true);
            self.can_edit_calibration = Some(true);
            self.can_edit_simulator_settings = Some(true);
        }
        self
    }
}

pub fn current_status() -> SessionStatus {
    CURRENT_STATUS
        .lock()
        .map(|slot| slot.clone())
        .unwrap_or_default()
        .with_role_authority()
}

pub fn station_app_name() -> &'static str {
    if current_status().station_role.as_deref() == Some("rrls") {
        "RRLS"
    } else {
        crate::app::APP_DISPLAY_NAME
    }
}

/// The station's own name from `GET /api/auth/session` `station_name`, else
/// the role's default.
pub fn station_name() -> String {
    station_name_of(&current_status())
}

/// [`station_name`] for a given session status.
pub fn station_name_of(status: &SessionStatus) -> String {
    if let Some(name) = status
        .station_name
        .as_deref()
        .map(str::trim)
        .filter(|name| !name.is_empty())
    {
        return name.chars().take(64).collect();
    }
    match status.station_role.as_deref() {
        Some("rrls") => "RRLS".into(),
        _ => "GroundStation".into(),
    }
}

pub fn is_admin() -> bool {
    let status = current_status();
    status.authenticated && !status.anonymous && status.roles.iter().any(|role| role == "admin")
}

pub(crate) static RRLS_CLOCK_RESET_SUPPORTED: std::sync::atomic::AtomicBool =
    std::sync::atomic::AtomicBool::new(false);

pub fn can_send_command(cmd: &str) -> bool {
    can_send_command_for_status(&current_status(), cmd)
}

/// On the RRLS, why the primary command link refuses `cmd` (None when it
/// would carry it), so a link problem is not reported as an account refusal.
pub fn primary_proxy_unavailable_reason(cmd: &str) -> Option<String> {
    let status = current_status();
    if !command_uses_primary_proxy(&status, cmd) {
        return None;
    }
    match status.command_proxy.as_ref() {
        Some(proxy)
            if proxy.supported
                && proxy.paired
                && proxy.connected
                && proxy.available
                && proxy.supported_commands.iter().any(|name| name == cmd) =>
        {
            None
        }
        Some(proxy) if proxy.supported && proxy.paired && proxy.connected && proxy.available => {
            Some("The primary ground station does not offer this command".into())
        }
        Some(proxy) if !proxy.reason.trim().is_empty() => {
            Some(format!("Primary GS link not ready: {}", proxy.reason))
        }
        _ => Some("Primary GS link not ready".into()),
    }
}

pub(crate) fn can_send_command_for_status(status: &SessionStatus, cmd: &str) -> bool {
    can_send_command_with_flags(status, cmd, &crate::control_flags::resolve(cmd))
}

/// [`can_send_command_for_status`] with `cmd`'s flags from the station's
/// action policy (`crate::control_flags`).
pub(crate) fn can_send_command_with_flags(
    status: &SessionStatus,
    cmd: &str,
    flags: &crate::control_flags::ControlFlags,
) -> bool {
    // An RRLS takes a `bypass_proxy` command (ABORT) also without the
    // primary and sends it on its own radio.
    if !flags.bypass_proxy
        && command_uses_primary_proxy(status, cmd)
        && !status.command_proxy.as_ref().is_some_and(|proxy| {
            proxy.supported
                && proxy.paired
                && proxy.connected
                && proxy.available
                && proxy.supported_commands.iter().any(|name| name == cmd)
        })
    {
        return false;
    }
    if status.station_role.as_deref() == Some("rrls")
        && cmd == "ResetTClock"
        && !RRLS_CLOCK_RESET_SUPPORTED.load(std::sync::atomic::Ordering::Relaxed)
    {
        return false;
    }
    if status.roles.iter().any(|role| role == "admin") {
        return true;
    }
    if !status.permissions.send_commands {
        return false;
    }
    // A close toggle is granted by its valve's entry (`permission_alias`).
    let permission = flags.permission_alias.as_deref().unwrap_or(cmd);
    status.allowed_commands.is_empty()
        || status
            .allowed_commands
            .iter()
            .any(|item| item == permission)
}

/// May edit the simulator's weather inputs and settings (the station's
/// `can_edit_simulator_settings`; an older station: `simulator_settings` or
/// command permission). Grants no command.
pub fn can_edit_simulator_settings() -> bool {
    can_edit_simulator_settings_for(&current_status())
}

pub(crate) fn can_edit_simulator_settings_for(status: &SessionStatus) -> bool {
    if status.signed_in_admin() {
        return true;
    }
    status.authenticated
        && !status.anonymous
        && status.can_edit_simulator_settings.unwrap_or(
            status.permissions.view_data
                && (status.permissions.simulator_settings || status.permissions.send_commands),
        )
}

pub fn can_view_data() -> bool {
    is_admin() || current_status().permissions.view_data
}

fn checklist_permission(status: &SessionStatus) -> bool {
    status.authenticated && !status.anonymous && status.permissions.view_data
}

/// The same signed-in data grant covers both checklist views. Sign-off is separate.
pub(crate) fn can_view_checklists() -> bool {
    checklist_permission(&current_status())
}

/// The page picker, split view and restored routes use one snapshot of station
/// grants. It carries no session credentials and grants no request authority.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(crate) struct PageAccess {
    pub data: bool,
    pub checklists: bool,
    pub commands: bool,
    pub firmware: bool,
    pub calibration: bool,
    pub voice: bool,
    pub camera: bool,
    pub manage_stream: bool,
}

impl PageAccess {
    pub(crate) fn current() -> Self {
        Self::from_session(&current_status())
    }

    /// Live and restored sessions already have station role defaults applied.
    pub(crate) fn from_session(status: &SessionStatus) -> Self {
        Self {
            data: status.permissions.view_data,
            checklists: checklist_permission(status),
            commands: status.permissions.send_commands,
            firmware: can_send_command_for_status(status, "FirmwareUpdate"),
            calibration: status.can_view_calibration.unwrap_or(false),
            voice: voice_permission(status),
            camera: camera_permission(status),
            manage_stream: stream_permission(status),
        }
    }
}

/// May upload board SD files (`upload_board_data`).
pub fn can_upload_board_data() -> bool {
    is_admin() || current_status().permissions.upload_board_data
}

pub fn can_view_actions() -> bool {
    is_admin() || current_status().permissions.send_commands
}

pub fn can_view_calibration() -> bool {
    is_admin() || current_status().can_view_calibration.unwrap_or(false)
}

pub fn can_edit_calibration() -> bool {
    is_admin() || current_status().can_edit_calibration.unwrap_or(false)
}

#[allow(dead_code)]
pub fn can_manage_stream() -> bool {
    stream_permission(&current_status())
}

fn stream_permission(status: &SessionStatus) -> bool {
    if status.roles.iter().any(|r| r == "stream_viewer")
        && !status
            .roles
            .iter()
            .any(|r| r == "stream_admin" || r == "admin")
    {
        return false;
    }
    status.authenticated
        && (status
            .roles
            .iter()
            .any(|r| r == "stream_master" || r == "stream_admin" || r == "admin")
            || status
                .allowed_commands
                .iter()
                .any(|command| command == "StreamControl"))
}

pub(super) fn camera_permission(status: &SessionStatus) -> bool {
    status.authenticated
        && !status.anonymous
        && (status.roles.iter().any(|r| r == "admin")
            || (status.permissions.view_data && status.permissions.camera_publish))
}

pub(super) fn voice_permission(status: &SessionStatus) -> bool {
    status.authenticated
        && !status.anonymous
        && (status.roles.iter().any(|r| r == "admin")
            || (status.permissions.view_data && status.permissions.voice_transmit))
}

pub fn can_publish_camera() -> bool {
    camera_permission(&current_status())
}

pub fn can_join_voice() -> bool {
    voice_permission(&current_status())
}
