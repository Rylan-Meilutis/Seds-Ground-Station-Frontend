//! Settings → Account: who this app is signed in as on the station, what
//! the account may do, and Sign in / Sign out. Stream-only viewers and the
//! watch use this same account entry.
use super::*;
use crate::app::session_view::SessionView;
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
        let named = session.filter(|s| s.session.authenticated && !s.session.anonymous);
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

/// The panel shares the dashboard's height with the current page. The
/// page, its scroll position and the station header stay mounted.
#[component]
pub(in crate::telemetry_dashboard) fn AccountPanel(theme: ThemeConfig) -> Element {
    let controller = use_hook(try_consume_context::<SessionView>);
    let Some(mut session) = controller else {
        return rsx! {};
    };
    if (session.account_open)() {
        let title = if session.signed_in() {
            "Account"
        } else {
            "Sign in"
        };
        return rsx! {
            section {
                "aria-label": "{title}",
                class: "gs-card gs-fit gs26-rail-account",
                onmounted: move |_| js_eval(include_str!("account_space.js")),
                onkeydown: move |event| {
                    if event.key() == Key::Escape {
                        event.stop_propagation();
                        session.account_open.set(false);
                    }
                },
                div { class:"gs-section-header",
                    h2 { "{title}" }
                    button { class:"gs-btn", r#type:"button",
                        onclick:move |_| session.account_open.set(false), "Close"
                    }
                }
                AccountSettings {theme, station_connected:true, expanded:true}
            }
        };
    }
    if (session.expired)() {
        return rsx! {
            div { class:"gs-notice gs-notice--warn gs-section-header", role:"status",
                button {class:"gs-btn gs-btn--ghost",r#type:"button",
                    onclick:move |_| session.open_account(), "Signed out — sign in again"
                }
                button {class:"gs-btn", r#type:"button",
                    onclick:move |_| session.expired.set(false), "Dismiss"
                }
            }
        };
    }
    rsx! {}
}

#[component]
pub(in crate::telemetry_dashboard) fn AccountSettings(
    theme: ThemeConfig,
    station_connected: bool,
    #[props(default = false)] expanded: bool,
) -> Element {
    let session = use_hook(try_consume_context::<SessionView>);
    let stamp = crate::app::session_view::use_access_stamp();
    let status = crate::auth::current_status();
    let mut show_form = use_signal(|| expanded);
    let station = crate::auth::station_name();
    let signed_in = status.authenticated && !status.anonymous;
    let named = status.username.as_deref().filter(|name| !name.is_empty());
    let allowed = status.permissions.send_commands;
    let pending = session.is_some_and(|s| (s.signing_out)());
    rsx! {
        div { class:"gs-fit", "data-testid":"account-settings",
            style:"display:grid; min-width:0; gap:var(--gs-space-3); color:{theme.text_primary};",
            if signed_in {
                div {class:"gs-section-header",
                    p {style:"margin:0;",
                        if let Some(user) = named {
                            "Signed in as " strong { "{user}" } " on {station}."
                        } else {
                            "Signed in on {station}."
                        }
                    }
                    super::info_modal::InfoButton {
                        title: "Account",
                        body: if allowed {
                            "Watch settings sync with your account. Your watch can connect to the station directly.".to_owned()
                        } else {
                            "Watch settings sync with your account. Actions stay hidden on your watch.".to_owned()
                        },
                    }
                }
                p {class:"gs-lead",
                    if allowed { "This account can send commands." }
                    else { "View only." }
                }
                if let Some(view) = session {
                    div { class:"gs-btn-row",
                        button {
                            r#type:"button", class:"gs-btn", disabled:pending,
                            onclick: move |_| view.sign_out(),
                            if pending { "Signing out…" } else { "Sign out" }
                        }
                    }
                    if (view.sign_out_failed)() {
                        p {class:"gs-notice gs-notice--warn", role:"status","Account changed. Check who is signed in."}
                    }
                }
            } else if station_connected && session.is_some() {
                if show_form() {
                    for (form_key, _) in crate::telemetry_dashboard::list_keys::keyed([stamp.login], u64::to_string) {
                        crate::app::SignInForm {key:"{form_key}", back_route:None}
                    }
                } else {
                    p { class:"gs-lead", "Viewing public data from {station}." }
                    div {class:"gs-btn-row",
                        button { r#type:"button", class:"gs-btn gs-btn--primary",
                            onclick:move |_| show_form.set(true), "Sign in"
                        }
                    }
                }
            } else {
                p {class:"gs-lead", "Connect to a station to sign in."}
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
