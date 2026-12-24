//! The one place a settings change asks for confirmation.
//!
//! Settings are not behind Actions: a setting needs only the account's
//! permission to change it. A setting that matters (it changes data,
//! calibration, recording, predictions or anything other users or devices
//! see) asks first instead: a dialog names the setting, the old and the new
//! value and what it affects. Cancel is the default button, and the confirm
//! button answers only a pointer (mouse, touch or pen): Enter, Space or a
//! keyboard shortcut never confirms. A confirmed change is logged on the
//! station (`POST /api/station/settings/confirmations`, an audit row only).
//!
//! Every setting declares its level:
//! - station settings in the station's own list
//!   (`GET /api/station/settings/access`, `confirm` and `affects` per row);
//!   a row without a level (an older station) asks first;
//! - app-local settings in [`LOCAL`] below. Per-device display preferences
//!   apply at once (`Level::None`).
//!
//! Callers: `if let Some(confirmed) = ask(id, old, new).await { save; on
//! success confirmed.record(); }`. `ask` returns `None` when cancelled.
use dioxus::prelude::*;
use std::{cell::RefCell, rc::Rc};

/// The station route that logs a confirmed change.
pub(crate) const AUDIT_PATH: &str = "/api/station/settings/confirmations";
/// App-local settings are named `app:<client section>.<setting>`.
pub(crate) const APP_PREFIX: &str = "app:";

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Level {
    /// Ask first and log the confirmed change on the station.
    Required,
    /// Apply at once.
    None,
}

/// One app-local setting's declaration.
#[derive(Clone, Copy, Debug)]
pub(crate) struct LocalSetting {
    pub id: &'static str,
    pub label: &'static str,
    pub level: Level,
    pub affects: &'static str,
}

const DEVICE_ONLY: &str = "This device only; nothing on the station changes.";

/// Every app-local setting (Settings > Client), by section. Each Client
/// section has at least one row (a test checks it); a setting this app saves
/// through [`ask`] must be listed here or in the station's list.
pub(crate) const LOCAL: &[LocalSetting] = &[
    LocalSetting {
        id: "app:account.device_name",
        label: "Device name",
        level: Level::Required,
        affects: "The name other users see for this device in the proximity lock status on the station.",
    },
    LocalSetting {
        id: "app:account.sign_in",
        label: "Sign in and remember me",
        level: Level::None,
        affects: DEVICE_ONLY,
    },
    LocalSetting {
        id: "app:layout.pages",
        label: "Pages, dashboard and data layout",
        level: Level::None,
        affects: DEVICE_ONLY,
    },
    LocalSetting {
        id: "app:tools.menu",
        label: "Tools menu: which tools show and their order",
        level: Level::None,
        affects: DEVICE_ONLY,
    },
    LocalSetting {
        id: "app:general.theme",
        label: "Theme, language and navigation style",
        level: Level::None,
        affects: DEVICE_ONLY,
    },
    LocalSetting {
        id: "app:map.layers",
        label: "Map layers, tiles and map cache",
        level: Level::None,
        affects: DEVICE_ONLY,
    },
    LocalSetting {
        id: "app:telemetry.display",
        label: "Telemetry units and display",
        level: Level::None,
        affects: DEVICE_ONLY,
    },
    LocalSetting {
        id: "app:data.filters",
        label: "Chart data filters",
        level: Level::None,
        affects: "The charts on this device only; recorded data is unchanged.",
    },
    LocalSetting {
        id: "app:history.local",
        label: "Local history",
        level: Level::None,
        affects: "History kept on this device only (clearing it asks in its own dialog).",
    },
    LocalSetting {
        id: "app:maintenance.local",
        label: "Caches and app maintenance",
        level: Level::None,
        affects: "Caches on this device only (clearing asks in its own dialog).",
    },
    LocalSetting {
        id: "app:keyboard.shortcuts",
        label: "Keyboard shortcuts",
        level: Level::None,
        affects: DEVICE_ONLY,
    },
    LocalSetting {
        id: "app:watch.layout",
        label: "Watch layout and alerts",
        level: Level::None,
        affects: "This account's watch only.",
    },
    LocalSetting {
        id: "app:station.selection",
        label: "Station this app connects to",
        level: Level::None,
        affects: DEVICE_ONLY,
    },
    LocalSetting {
        id: "app:about.info",
        label: "About (information only)",
        level: Level::None,
        affects: DEVICE_ONLY,
    },
    LocalSetting {
        id: "app:alerts.shared_dismiss_opt_out",
        label: "Shared alert dismissal opt-out",
        level: Level::Required,
        affects: "Whether alerts other users dismiss are also dismissed here, and whether your dismissals reach them.",
    },
];

/// What the dialog shows for a setting.
#[derive(Clone, Debug, PartialEq)]
pub(crate) struct Declared {
    pub label: String,
    pub level: Level,
    pub affects: String,
}

pub(super) const SHARED: &str = "Every user and device connected to this station sees the change.";

/// The declaration of `setting`: [`LOCAL`] for `app:` ids, else the
/// station's list. Anything not declared asks first.
pub(crate) fn declared(setting: &str) -> Declared {
    declared_in(super::settings_access::ACCESS.peek().current(), setting)
}

pub(crate) fn declared_in(known: &super::settings_access::Known, setting: &str) -> Declared {
    if setting.starts_with(APP_PREFIX) {
        return LOCAL.iter().find(|row| row.id == setting).map_or_else(
            || Declared {
                label: setting.trim_start_matches(APP_PREFIX).to_owned(),
                level: Level::Required,
                affects: DEVICE_ONLY.into(),
            },
            |row| Declared {
                label: row.label.into(),
                level: row.level,
                affects: row.affects.into(),
            },
        );
    }
    let row = match known {
        super::settings_access::Known::Loaded(access) => {
            access.settings.iter().find(|row| row.id == setting)
        }
        _ => None,
    };
    let Some(row) = row else {
        return Declared {
            label: setting.trim_start_matches("parameter:").replace('_', " "),
            level: Level::Required,
            affects: SHARED.into(),
        };
    };
    Declared {
        label: if row.label.trim().is_empty() {
            row.id.clone()
        } else {
            row.label.clone()
        },
        level: match row.confirm.as_deref() {
            Some("none") => Level::None,
            _ => Level::Required,
        },
        affects: Some(row.affects.trim())
            .filter(|text| !text.is_empty())
            .unwrap_or(SHARED)
            .to_owned(),
    }
}

/// One change the dialog asks about.
#[derive(Clone, Debug, PartialEq)]
pub(crate) struct Shown {
    pub setting: String,
    pub label: String,
    pub from: String,
    pub to: String,
    pub affects: String,
}

#[derive(Clone)]
struct Pending {
    identity: Rc<()>,
    shown: Shown,
    reply: Rc<RefCell<Option<futures_channel::oneshot::Sender<bool>>>>,
}

static PENDING: GlobalSignal<Option<Pending>> = Signal::global(|| None);

fn answer(value: bool) {
    let pending = PENDING.write().take();
    if let Some(pending) = pending
        && let Some(reply) = pending.reply.borrow_mut().take()
    {
        let _ = reply.send(value);
    }
}

/// A change the operator confirmed (or one that needs no dialog). Call
/// [`Confirmed::record`] once the station accepted it.
pub(crate) struct Confirmed {
    audit: Option<(
        Shown,
        Result<Rc<super::recording_download::ExportOwner>, String>,
    )>,
}

impl Confirmed {
    /// Create one request from the reviewed text and original account.
    pub(super) fn audit_request(
        self,
    ) -> Option<impl std::future::Future<Output = Result<serde_json::Value, String>> + 'static>
    {
        let (shown, owner) = self.audit?;
        let body = serde_json::json!({
            "setting": shown.setting,
            "from": clip(&shown.from),
            "to": clip(&shown.to),
            "device": clip(&super::proximity_lock_view::this_device_name()),
        });
        let request = super::station_settings_request::post_captured_independent::<
            _,
            serde_json::Value,
        >(AUDIT_PATH, &body, owner);
        Some(request)
    }

    /// Logs a confirmed change on the station (best effort, audit only).
    pub(crate) fn record(self) {
        if let Some(request) = self.audit_request() {
            spawn(async move {
                let _ = request.await;
            });
        }
    }
}

/// The changed values between two saved documents, as the confirmation's
/// old and new text ("tank volume l 15.8, …"). Unchanged: "no change".
pub(crate) fn json_diff(
    old: &impl serde::Serialize,
    new: &impl serde::Serialize,
) -> (String, String) {
    fn walk(prefix: &str, value: &serde_json::Value, rows: &mut Vec<(String, String)>) {
        match value {
            serde_json::Value::Object(map) => {
                for (key, value) in map {
                    let name = if prefix.is_empty() {
                        key.replace('_', " ")
                    } else {
                        format!("{prefix} {}", key.replace('_', " "))
                    };
                    walk(&name, value, rows);
                }
            }
            serde_json::Value::String(text) => rows.push((prefix.to_owned(), text.clone())),
            serde_json::Value::Null => rows.push((prefix.to_owned(), "not set".into())),
            other => rows.push((prefix.to_owned(), other.to_string())),
        }
    }
    let flat = |value: &dyn erased::Value| {
        let mut rows = Vec::new();
        walk("", &value.json(), &mut rows);
        rows
    };
    let (old, new) = (flat(old), flat(new));
    let (mut from, mut to) = (Vec::new(), Vec::new());
    for (name, value) in &new {
        let before = old
            .iter()
            .find(|(n, _)| n == name)
            .map_or("not set", |(_, v)| v.as_str());
        if before != value {
            from.push(format!("{name} {before}"));
            to.push(format!("{name} {value}"));
        }
    }
    for (name, value) in &old {
        if !new.iter().any(|(n, _)| n == name) {
            from.push(format!("{name} {value}"));
            to.push(format!("{name} removed"));
        }
    }
    if from.is_empty() {
        return ("no change".into(), "no change".into());
    }
    (from.join(", "), to.join(", "))
}

mod erased {
    pub(super) trait Value {
        fn json(&self) -> serde_json::Value;
    }
    impl<T: serde::Serialize> Value for T {
        fn json(&self) -> serde_json::Value {
            serde_json::to_value(self).unwrap_or_default()
        }
    }
}

/// A long change list keeps its first 400 characters in the dialog.
fn shorten(text: &str) -> String {
    if text.chars().count() <= 400 {
        return text.to_owned();
    }
    format!("{}…", text.chars().take(400).collect::<String>())
}

fn clip(text: &str) -> String {
    text.chars().take(200).collect()
}

/// Asks before changing `setting` from `from` to `to`, when its declared
/// level requires it. `None`: cancelled (leave the old value in place).
pub(crate) async fn ask(
    setting: &str,
    from: impl Into<String>,
    to: impl Into<String>,
) -> Option<Confirmed> {
    ask_declared(setting, declared(setting), from.into(), to.into()).await
}

/// Use the same declaration the caller will recheck before saving.
pub(super) async fn ask_declared(
    setting: &str,
    declared: Declared,
    from: String,
    to: String,
) -> Option<Confirmed> {
    if declared.level == Level::None || from == to {
        return Some(Confirmed { audit: None });
    }
    open(setting, declared.label, from, to, declared.affects).await
}

async fn open(
    setting: &str,
    label: String,
    from: String,
    to: String,
    affects: String,
) -> Option<Confirmed> {
    #[cfg(test)]
    if let Some(value) = AUTO_ANSWER.with(std::cell::Cell::get) {
        return value.then_some(Confirmed { audit: None });
    }
    // Bound to the station and account of the moment of asking.
    let owner = super::recording_download::ExportOwner::capture_ordinary_selected(|| true);
    let shown = Shown {
        setting: setting.to_owned(),
        label,
        from: shorten(&from),
        to: shorten(&to),
        affects,
    };
    let (sender, receiver) = futures_channel::oneshot::channel();
    // A newer question replaces an unanswered one, which counts as Cancel.
    answer(false);
    *PENDING.write() = Some(Pending {
        identity: Rc::new(()),
        shown: shown.clone(),
        reply: Rc::new(RefCell::new(Some(sender))),
    });
    match receiver.await {
        Ok(true) => Some(Confirmed {
            audit: Some((shown, owner)),
        }),
        _ => None,
    }
}

/// [`ask`] for a setting whose id the station serves at run time (the
/// load-cell inputs): the station's row declares its level.
pub(crate) async fn ask_served(
    setting: &str,
    from: impl Into<String>,
    to: impl Into<String>,
) -> Option<Confirmed> {
    ask(setting, from, to).await
}

/// [`ask`] for one save that changes several served settings together (a
/// station parameter group): asks when any of them requires it, named
/// `label`. The audit row names the first id.
pub(crate) async fn ask_group(
    ids: &[String],
    label: String,
    from: impl Into<String>,
    to: impl Into<String>,
) -> Option<Confirmed> {
    let (from, to) = (from.into(), to.into());
    let rows: Vec<Declared> = ids.iter().map(|id| declared(id)).collect();
    let Some(first) = ids.first() else {
        return Some(Confirmed { audit: None });
    };
    if rows.iter().all(|row| row.level == Level::None) || from == to {
        return Some(Confirmed { audit: None });
    }
    let affects = rows
        .iter()
        .map(|row| row.affects.as_str())
        .fold(Vec::<&str>::new(), |mut all, text| {
            if !all.contains(&text) {
                all.push(text);
            }
            all
        })
        .join(" ");
    let label = if ids.len() == 1 {
        rows[0].label.clone()
    } else {
        label
    };
    open(first, label, from, to, affects).await
}

/// A change its own dialog already confirmed (a typed phrase, a review
/// step): no second dialog, but the confirmed change is logged the same way.
pub(crate) fn confirmed_elsewhere(
    setting: &str,
    from: impl Into<String>,
    to: impl Into<String>,
) -> Confirmed {
    let declared = declared(setting);
    if declared.level == Level::None {
        return Confirmed { audit: None };
    }
    let owner = super::recording_download::ExportOwner::capture_ordinary_selected(|| true);
    Confirmed {
        audit: Some((
            Shown {
                setting: setting.to_owned(),
                label: declared.label,
                from: from.into(),
                to: to.into(),
                affects: declared.affects,
            },
            owner,
        )),
    }
}

#[cfg(test)]
thread_local! {
    static AUTO_ANSWER: std::cell::Cell<Option<bool>> = const { std::cell::Cell::new(None) };
}

/// Tests of other behaviour (request ownership, transport) that drive a real
/// component through a setting: every question on this thread is answered at
/// once, with no dialog and no audit row. The dialog has its own tests.
#[cfg(test)]
pub(crate) fn auto_answer_for_test(value: Option<bool>) {
    AUTO_ANSWER.with(|auto| auto.set(value));
}

/// Cancels the open question when it asks about `setting` (it answers
/// Cancel, so the caller leaves the old value in place).
pub(crate) fn cancel_pending(setting: &str) {
    let open = PENDING
        .peek()
        .as_ref()
        .is_some_and(|pending| pending.shown.setting == setting);
    if open {
        answer(false);
    }
}

/// The open question, for tests and the dialog.
pub(crate) fn pending() -> Option<Shown> {
    PENDING.read().as_ref().map(|pending| pending.shown.clone())
}

/// The dialog, mounted once beside the command confirmation.
#[component]
pub(crate) fn SettingConfirmHost() -> Element {
    use_drop(|| answer(false));
    let mut cancel_node = use_signal(|| None::<Rc<MountedData>>);
    let mut armed = use_signal(|| false);
    use_effect(move || {
        // Each new question starts disarmed with Cancel focused.
        let current = PENDING
            .read()
            .as_ref()
            .map(|pending| pending.identity.clone());
        armed.set(false);
        if let (Some(_), Some(mounted)) = (current, cancel_node.read().clone()) {
            spawn(async move {
                let _ = mounted.set_focus(true).await;
            });
        }
    });
    let Some(shown) = pending() else {
        return rsx! {};
    };
    rsx! { SettingConfirmDialog {
        shown,
        on_cancel: move |_| answer(false),
        on_confirm: move |_| answer(true),
        on_cancel_mounted: move |node| cancel_node.set(Some(node)),
        armed,
    } }
}

/// The dialog's markup (also rendered directly by tests).
#[component]
pub(crate) fn SettingConfirmDialog(
    shown: Shown,
    on_cancel: EventHandler<()>,
    on_confirm: EventHandler<()>,
    #[props(default)] on_cancel_mounted: EventHandler<Rc<MountedData>>,
    armed: Signal<bool>,
) -> Element {
    rsx! {
        style {{DIALOG_CSS}}
        div { class: "gs26-setting-confirm-backdrop",
            onkeydown: move |event: KeyboardEvent| {
                match event.key() {
                    Key::Escape => on_cancel.call(()),
                    // Enter and Space never confirm: on Cancel they cancel,
                    // anywhere else they do nothing.
                    Key::Enter => { event.prevent_default(); on_cancel.call(()); }
                    Key::Character(c) if c == " " => { event.prevent_default(); on_cancel.call(()); }
                    // Focus stays on Cancel: Tab cannot leave the dialog for
                    // a control behind it (the confirm button takes no focus).
                    Key::Tab => event.prevent_default(),
                    _ => {}
                }
            },
            div { class: "gs26-modal gs26-setting-confirm", role: "alertdialog", "aria-modal": "true",
                "aria-labelledby": "gs26-setting-confirm-title", "aria-describedby": "gs26-setting-confirm-change",
                "data-setting-confirm": "{shown.setting}",
                h2 { id: "gs26-setting-confirm-title", "Change {shown.label}?" }
                dl { id: "gs26-setting-confirm-change",
                    div { dt { "Setting" } dd { "{shown.label}" } }
                    div { dt { "Now" } dd { "data-setting-from": "", "{shown.from}" } }
                    div { dt { "New" } dd { "data-setting-to": "", "{shown.to}" } }
                    div { dt { "Affects" } dd { "data-setting-affects": "", "{shown.affects}" } }
                }
                p { class: "gs26-setting-confirm-note", "The change is logged on the station with your name and this device." }
                div { class: "gs26-setting-confirm-buttons",
                    button { r#type: "button", class: "gs-btn", autofocus: true, "data-setting-cancel": "",
                        onmounted: move |event| on_cancel_mounted.call(event.data()),
                        onclick: move |_| on_cancel.call(()),
                        "Cancel"
                    }
                    PointerConfirm { class: "gs-btn gs-btn--primary".to_string(), test_id: "setting-confirm-button".to_string(),
                        armed, on_confirm: move |_| on_confirm.call(()), "Change setting" }
                }
            }
        }
    }
}

/// A confirm button that only a pointer (mouse, touch, pen) presses: it
/// cannot take focus and has no click handler, so Enter, Space or a
/// keyboard shortcut never activate it. Every settings confirmation uses it
/// (this dialog, the re-zero dialog).
#[component]
pub(crate) fn PointerConfirm(
    #[props(default)] class: String,
    #[props(default)] style: String,
    /// `data-testid`, naming the button for tests.
    #[props(default)]
    test_id: String,
    #[props(default)] disabled: bool,
    armed: Signal<bool>,
    on_confirm: EventHandler<()>,
    children: Element,
) -> Element {
    let mut armed = armed;
    rsx! {
        button { r#type: "button", class: "{class}", style: "{style}", tabindex: "-1", disabled,
            "data-pointer-confirm": "", "data-testid": "{test_id}",
            onpointerdown: move |event: PointerEvent| { if event.is_primary() && !disabled { armed.set(true); } },
            onpointerleave: move |_| armed.set(false),
            onpointercancel: move |_| armed.set(false),
            onpointerup: move |event: PointerEvent| {
                if event.is_primary() && armed() && !disabled { armed.set(false); on_confirm.call(()); }
            },
            {children}
        }
    }
}

pub(super) const DIALOG_CSS: &str = r#"
.gs26-setting-confirm-backdrop{position:fixed;inset:0;z-index:200001;background:#000a;display:flex;align-items:center;justify-content:center;padding:16px;box-sizing:border-box}
.gs26-setting-confirm{width:min(100%,480px);max-height:90vh;overflow:auto;background:var(--gs26-panel-background,#142534);color:var(--gs26-app-text,#e5e7eb);border:1px solid var(--gs26-border,#526579);border-radius:14px;padding:20px;box-sizing:border-box;box-shadow:0 12px 60px #0008}
.gs26-setting-confirm h2{margin:0 0 12px;font-size:19px;line-height:1.3;overflow-wrap:anywhere}
.gs26-setting-confirm dl{display:grid;gap:8px;margin:0;container:change-details / inline-size}
.gs26-setting-confirm dl>div{display:grid;grid-template-columns:minmax(64px,auto) minmax(0,1fr);gap:10px;align-items:baseline}
@container change-details (max-width:22em){
  .gs26-setting-confirm dl>div{grid-template-columns:minmax(0,1fr);gap:var(--gs-space-1)}
}
.gs26-setting-confirm dt{font-size:13px;font-weight:600;color:var(--gs-text-muted,#94a3b8)}
.gs26-setting-confirm dd{margin:0;line-height:1.45;overflow-wrap:anywhere}
.gs26-setting-confirm-note{margin:14px 0 0;font-size:13px;color:var(--gs-text-muted,#94a3b8)}
.gs26-setting-confirm-buttons{display:flex;justify-content:flex-end;flex-wrap:wrap;gap:12px;margin-top:18px}
.gs26-setting-confirm-buttons .gs-btn{min-height:44px;padding:10px 18px;width:auto;max-width:100%;height:auto!important;line-height:1.4!important;white-space:normal}
.gs26-setting-confirm-buttons .gs-btn.gs-btn--primary:enabled{background:var(--gs-accent);border-color:var(--gs-accent);color:var(--gs-surface)}
.gs26-setting-confirm-buttons button[autofocus]:focus{outline:2px solid var(--gs-accent);outline-offset:2px}
"#;

#[cfg(test)]
#[path = "setting_confirm_tests.rs"]
mod tests;
