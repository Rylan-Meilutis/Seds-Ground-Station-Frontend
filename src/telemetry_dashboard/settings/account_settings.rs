//! Settings → Account: who this app is signed in as on the station, what
//! the account may do, and Sign in / Sign out. The header has the same
//! button; this is the place the watch points to ("Settings → Account →
//! Sign in") for the watch's direct link.
use super::*;
use crate::telemetry_dashboard::layout::ThemeConfig;

/// What Settings → Account shows for a session.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(in crate::telemetry_dashboard) struct AccountView {
    /// Named user, None for no session or an anonymous one.
    pub user: Option<String>,
    pub can_send_commands: bool,
}

impl AccountView {
    pub(in crate::telemetry_dashboard) fn of(
        session: Option<&crate::auth::StoredAuthSession>,
    ) -> Self {
        let named = session.filter(|s| !s.session.anonymous);
        Self {
            user: named
                .and_then(|s| s.session.username.clone())
                .filter(|u| !u.is_empty()),
            can_send_commands: named.is_some_and(|s| s.session.permissions.send_commands),
        }
    }

    /// The section's summary line in the settings list.
    pub(in crate::telemetry_dashboard) fn summary(&self) -> String {
        match &self.user {
            Some(user) => format!("Signed in as {user}"),
            None => "Not signed in · sign in for commands and the watch".to_string(),
        }
    }
}

/// Signs out (revoking the session on the station) or, signed out, opens
/// the station's sign-in page. Shared by the header button and Settings →
/// Account.
pub(in crate::telemetry_dashboard) fn sign_in_or_out(nav: dioxus_router::Navigator) {
    if crate::auth::current_session().is_some() {
        let base = UrlConfig::base_http();
        let skip_tls = UrlConfig::_skip_tls_verify();
        spawn(async move {
            let _ = crate::auth::logout(&base, skip_tls).await;
            crate::auth::clear_current_session();
            set_dashboard_alive(false);
            bump_ws_epoch();
            reconnect_and_reseed_after_auth_change();
            let _ = nav.replace(Route::Login {});
        });
    } else {
        set_dashboard_alive(false);
        bump_ws_epoch();
        crate::auth::clear_current_session();
        let _ = nav.replace(Route::Login {});
    }
}

#[component]
pub(in crate::telemetry_dashboard) fn AccountSettings(
    theme: ThemeConfig,
    station_connected: bool,
) -> Element {
    let nav = dioxus_router::use_navigator();
    let view = AccountView::of(crate::auth::current_session().as_ref());
    let station = crate::auth::station_name();
    let card = format!(
        "padding:16px; border-radius:14px; border:1px solid {}; background:{}; display:flex; flex-direction:column; gap:10px; max-width:640px;",
        theme.border, theme.panel_background
    );
    let muted = format!(
        "color:{}; font-size:0.9rem; margin:0;",
        theme.text_secondary
    );
    let button = format!(
        "align-self:flex-start; min-height:44px; padding:6px 16px; border-radius:10px; border:1px solid {}; background:{}; color:{}; font-weight:700; cursor:pointer;",
        theme.button_border, theme.button_background, theme.button_text
    );
    rsx! {
        div { style: "{card}", "data-testid": "account-settings",
            match &view.user {
                Some(user) => rsx! {
                    p { style: "margin:0; font-size:1.05rem;", "Signed in as " strong { "{user}" } " on {station}." }
                    p { style: "{muted}",
                        if view.can_send_commands {
                            "This account can send commands. Your watch settings sync with it, and the watch can reach the station by itself (direct link) with a token for this account."
                        } else {
                            "This account can view data but not send commands. Your watch settings sync with it; the watch's Actions page stays hidden."
                        }
                    }
                    button { r#type: "button", style: "{button}", onclick: move |_| sign_in_or_out(nav), "Sign out" }
                },
                None if station_connected => rsx! {
                    p { style: "margin:0; font-size:1.05rem;", "Not signed in" }
                    p { style: "{muted}",
                        "You see what {station} shares with everyone. Sign in with your station account to send commands, "
                        "keep your watch settings with your account and let your watch reach the station by itself (direct link)."
                    }
                    button { r#type: "button", style: "{button}", onclick: move |_| sign_in_or_out(nav), "Sign in" }
                },
                None => rsx! {
                    p { style: "margin:0; font-size:1.05rem;", "Not signed in" }
                    p { style: "{muted}", "Connect to a station, then sign in here with your station account." }
                },
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::auth::StoredAuthSession;

    fn session(username: Option<&str>, anonymous: bool, send_commands: bool) -> StoredAuthSession {
        serde_json::from_value(serde_json::json!({
            "token": "t",
            "session": {"username": username, "anonymous": anonymous, "authenticated": !anonymous,
                        "permissions": {"view_data": true, "send_commands": send_commands},
                        "expires_at_ms": null, "session_type": null}
        }))
        .unwrap()
    }

    #[test]
    fn account_view_names_only_named_sessions() {
        let none = AccountView::of(None);
        assert_eq!(none.user, None);
        assert!(none.summary().starts_with("Not signed in"));
        let anonymous = AccountView::of(Some(&session(None, true, false)));
        assert_eq!(anonymous.user, None);
        assert!(!anonymous.can_send_commands);
        let viewer = AccountView::of(Some(&session(Some("ada"), false, false)));
        assert_eq!(viewer.summary(), "Signed in as ada");
        assert!(!viewer.can_send_commands);
        let operator = AccountView::of(Some(&session(Some("ada"), false, true)));
        assert!(operator.can_send_commands);
        // An anonymous session never counts as a named one, whatever it says.
        assert_eq!(
            AccountView::of(Some(&session(Some("x"), true, true))).user,
            None
        );
    }
}
