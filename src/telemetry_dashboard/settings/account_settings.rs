//! The account page: who this app is signed in as on the station, what the
//! account may do, Sign in / Sign out and the proximity lock on this device.
//! One page, opened from the sidebar's Account and from the Account row in
//! Settings; stream-only viewers and the watch use this same page.
use super::*;
use crate::app::session_view::SessionView;
use crate::telemetry_dashboard::layout::ThemeConfig;

/// What the account page shows for a session.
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

// The account page owns one history entry while open, so Back (Android's
// back gesture, the edge swipe, a browser's Back) closes it, and Escape does
// too. It waits for a closing phone navigation pop-out to give back its own
// entry first. Closing any other way removes the entry again.
const ACCOUNT_DIALOG_JS: &str = r#"
window.__gs26AccountEnd?.();
(() => {
  const MARK = 'gs26Account';
  const ours = () => !!(history.state && history.state[MARK] === true);
  const close = () => document.querySelector('[data-account-close]')?.click();
  let done = false, pushed = false;
  const onPop = () => { if (!done && pushed && !ours()) { pushed = false; close(); } };
  const onKey = e => {
    if ((e.key !== 'Escape' && e.key !== 'Esc') || !document.querySelector('[data-account-dialog]')) return;
    // A dialog inside the account page (an explanation) keeps its Escape.
    if (e.target?.closest?.('.gs26-info-backdrop,.gs26-setting-confirm-backdrop')) return;
    e.preventDefault(); e.stopPropagation(); close();
  };
  addEventListener('popstate', onPop);
  addEventListener('keydown', onKey, true);
  (async () => {
    if (window.__gs26NavBack) await window.__gs26NavBack;
    if (done) return;
    if (!ours()) history.pushState({ [MARK]: true }, '', location.href);
    pushed = true;
  })();
  window.__gs26AccountEnd = () => {
    done = true;
    removeEventListener('popstate', onPop);
    removeEventListener('keydown', onKey, true);
    delete window.__gs26AccountEnd;
    if (ours()) history.back();
  };
  document.querySelector('[data-account-dialog]')?.focus({ preventScroll: true });
})();
"#;

/// The one account page: the sidebar's Account (or Sign in) and the Account
/// row in Settings both open it. A dialog above the current page (and above
/// Settings), a full page on a phone; the page under it stays mounted.
#[component]
pub(in crate::telemetry_dashboard) fn AccountDialog(theme: ThemeConfig) -> Element {
    let controller = use_hook(try_consume_context::<SessionView>);
    match controller {
        Some(session) if (session.account_open)() => rsx! { OpenAccountDialog { theme } },
        _ => rsx! {},
    }
}

#[component]
fn OpenAccountDialog(theme: ThemeConfig) -> Element {
    let mut session = use_context::<SessionView>();
    use_hook(|| js_eval(ACCOUNT_DIALOG_JS));
    use_drop(|| js_eval("window.__gs26AccountEnd?.();"));
    let title = if session.signed_in() {
        "Account"
    } else {
        "Sign in"
    };
    rsx! {
        style { {include_str!("../controls.css")} }
        style { {include_str!("account_dialog.css")} }
        div { class: "gs26-account-overlay",
            onclick: move |_| session.account_open.set(false),
            section { class: "gs26-account-dialog", role: "dialog", "aria-modal": "true",
                "aria-labelledby": "gs26-account-title", tabindex: "-1", "data-account-dialog": "",
                // The same control colours as Settings (controls.css).
                style: "--gs-control-bg:{theme.button_background};--gs-control-border:{theme.button_border};--gs-control-text:{theme.button_text};--gs-field-bg:{theme.panel_background_alt};--gs-field-text:{theme.text_primary};",
                onclick: move |event| event.stop_propagation(),
                div { class: "gs-section-header gs26-account-header",
                    h2 { id: "gs26-account-title", "{title}" }
                    button { class: "gs-btn", r#type: "button", "data-account-close": "",
                        onclick: move |_| session.account_open.set(false), "Close"
                    }
                }
                AccountPage { theme: theme.clone(), expanded: true }
            }
        }
    }
}

/// Everything about this app's account on the station: who is signed in,
/// Sign in / Sign out and, per device, the proximity lock. Shown by
/// AccountDialog, and as the whole of Settings for a stream-only viewer.
#[component]
pub(in crate::telemetry_dashboard) fn AccountPage(
    theme: ThemeConfig,
    #[props(default = false)] expanded: bool,
) -> Element {
    let station_connected = use_hook(try_consume_context::<SessionView>).is_some();
    rsx! {
        AccountSettings { theme, station_connected, expanded }
        // Per user and per device: who takes part in the station's
        // proximity lock from here. The lock's rules stay in Ground Station > Safety.
        if station_connected {
            div { class: "gs-card", "data-account-proximity": "", style: "min-width:0;box-sizing:border-box;",
                super::proximity_lock_view::ProximityUserSettings {}
            }
        }
    }
}

/// A signed-in session that ended: a notice above the page offering to sign
/// in again (it opens the account page).
#[component]
pub(in crate::telemetry_dashboard) fn SessionExpiredNotice() -> Element {
    let controller = use_hook(try_consume_context::<SessionView>);
    let Some(mut session) = controller else {
        return rsx! {};
    };
    if !(session.expired)() || (session.account_open)() {
        return rsx! {};
    }
    rsx! {
        div { class:"gs-notice gs-notice--warn gs-section-header", role:"status",
            button {class:"gs-btn gs-btn--ghost",r#type:"button",
                onclick:move |_| session.open_account(), "Signed out — sign in again"
            }
            button {class:"gs-btn", r#type:"button",
                onclick:move |_| session.expired.set(false), "Dismiss"
            }
        }
    }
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
