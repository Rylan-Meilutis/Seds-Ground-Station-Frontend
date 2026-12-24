//! The one header row of Settings: Back, the path and Close (msg122). It
//! stays at the top while the page scrolls. At the root it shows only
//! "Settings"; inside a section the path is "Settings › Client › Layout",
//! where "Settings" and the scope can be tapped.
use super::js_eval;
use super::settings_navigation::{self, LEAVE_REQUEST, Leave};
use dioxus::prelude::*;

// Escape goes one level up, and closes Settings at the root. A dialog opened
// inside Settings (an explanation, a confirmation) takes its own Escape.
const ESCAPE_JS: &str = r#"
if (!window.__gs26SettingsEscape) {
  window.__gs26SettingsEscape = true;
  document.addEventListener('keydown', e => {
    if ((e.key !== 'Escape' && e.key !== 'Esc') || e.defaultPrevented) return;
    const header = document.querySelector('[data-settings-header]');
    if (!header) return;
    const inner = '[role=dialog],[aria-modal=true],.gs26-info-backdrop,.gs26-setting-confirm-backdrop,.paired-modal-shade';
    if (e.target?.closest?.(inner) || document.querySelector('.gs26-settings ' + inner)) return;
    // One level up through Back (hidden on a wide window but still there), or
    // Close at the first page. Back asks first about unsaved changes.
    (header.querySelector('[data-settings-back]') || header.querySelector('[data-settings-close]'))?.click();
  });
}
"#;

const HEADER_CSS: &str = r#"
.gs26-settings-header{position:sticky;top:0;z-index:5;display:flex;flex-wrap:wrap;align-items:center;gap:var(--gs-space-2);margin:0 0 var(--gs-space-2);padding:var(--gs-space-1) 0;background:var(--gs26-settings-header-bg,transparent)}
/* Phones: Settings fills the screen; no card margins above the header. */
@media (max-width:600px){
  .gs26-settings-overlay{padding:0!important}
  .gs26-settings-dialog{border:0!important;border-radius:0!important;box-shadow:none!important;padding:0 var(--gs-space-2) var(--gs-space-4)!important;min-height:100%;box-sizing:border-box;width:100%!important}
  .gs26-settings-overlay>.gs26-settings-dialog[style*="height:min"]{height:100%!important;max-height:none!important;padding-bottom:0!important}
  .gs26-settings{padding:0 0 var(--gs-space-3)!important}
  .gs26-settings-route{padding:0!important}
}
/* The root's footnote: where these settings are kept. */
.gs26-settings-footnote{display:flex;align-items:center;gap:2px;margin:var(--gs-space-2) 0 0;font-size:var(--gs-text-sm,13px);color:var(--gs-text-muted)}
.gs26-settings .gs26-settings-header>button{flex:none;width:auto}
.gs26-settings-header>h1{flex:1 1 auto;min-width:0;margin:0;font:600 var(--gs-text-base,15px)/1.3 var(--gs-font)}
.gs26-settings .gs26-settings-header>[data-settings-back]{display:inline-flex;align-items:center;justify-content:center;min-width:44px;padding:4px 10px!important}
.gs26-settings .gs26-settings-header>[data-settings-back][hidden]{display:none!important}
.gs26-settings-header>[data-settings-back] svg{width:20px;height:20px;fill:none;stroke:currentColor;stroke-width:2.2;stroke-linecap:round;stroke-linejoin:round}
.gs26-settings .gs26-settings-header>[data-settings-close]{min-height:36px;padding:4px 12px!important}
.gs26-settings-path{flex:1 1 auto;min-width:0}
.gs26-settings-path ol{display:flex;align-items:center;margin:0;padding:0;list-style:none;flex-wrap:nowrap;min-width:0}
.gs26-settings-path li{display:flex;align-items:center;min-width:0;flex:0 100 auto;white-space:nowrap}
.gs26-settings-path li[aria-current]{flex:0 1 auto;min-width:0}
.gs26-settings-path li+li::before{content:"\203A";padding:0 var(--gs-space-1);color:var(--gs-text-muted);flex:none}
.gs26-settings .gs26-settings-path button{min-width:0;max-width:100%;overflow:hidden;text-overflow:ellipsis;white-space:nowrap;border:0;background:none;padding:6px 2px!important;color:var(--gs-text-muted);font-weight:600!important}
.gs26-settings-path h2{margin:0;font:600 var(--gs-text-base,15px)/1.3 var(--gs-font);white-space:normal;overflow-wrap:break-word}
.gs26-settings-header{container-type:inline-size}
/* Narrow: the path stays on one line. The middle gives way first ("Settings"
   goes, the scope shortens); the open section stays whole. */
@container (max-width:480px){
  .gs26-settings-path li:first-child:nth-last-child(n+3){display:none}
  .gs26-settings-path li:first-child:nth-last-child(n+3)+li::before{content:none}
}
@container (max-width:360px){
  .gs26-settings-path li:not([aria-current]){display:none}
  .gs26-settings-path li[aria-current]::before{content:none}
}
"#;

// The system Back (Android's back gesture, a browser's Back button) does
// what the header's Back does: one level up, and at the first page it closes
// Settings. While Settings is open it keeps one history entry of its own on
// top; that entry is removed when Settings closes. A dialog inside Settings
// (unsaved changes, a confirmation) keeps the press for itself.
const SYSTEM_BACK_JS: &str = r#"
window.__gs26SettingsBackEnd?.();
const MARK = 'gs26Settings';
const ours = () => !!(history.state && history.state[MARK] === true);
const push = () => { if (!ours()) history.pushState({ [MARK]: true }, '', location.href); };
const onPop = () => {
  if (ours() || !document.querySelector('[data-settings-header]')) return;
  push();
  if (document.querySelector('[data-settings-unsaved],[data-setting-confirm],.gs26-modal[role=dialog]')) return;
  (document.querySelector('[data-settings-back]') || document.querySelector('[data-settings-close]'))?.click();
};
push();
addEventListener('popstate', onPop);
window.__gs26SettingsBackEnd = () => {
  removeEventListener('popstate', onPop);
  delete window.__gs26SettingsBackEnd;
  if (ours()) history.back();
};
"#;

// Opening another page starts at its top; the scroll position of the page
// before is not carried over.
const SCROLL_TOP_JS: &str = r#"
for (let node = document.querySelector('[data-settings-header]')?.parentElement; node && node !== document.body; node = node.parentElement) {
  if (/(auto|scroll)/.test(getComputedStyle(node).overflowY) && node.scrollHeight > node.clientHeight) { node.scrollTop = 0; break; }
}
"#;

/// Scrolls the open page to the first heading or label that starts with
/// `part` (a part chosen in the list), after the page has opened.
pub(super) fn scroll_to_part_js(part: &str) -> String {
    let part = serde_json::to_string(&part.to_lowercase()).unwrap_or_default();
    format!(
        r#"setTimeout(() => {{
  const part = {part};
  const pages = document.querySelectorAll('.gs26-settings-page');
  const all = [...pages].flatMap(p => [...p.querySelectorAll('h2,h3,h4,b,strong,span,div,label,summary')])
    .filter(e => e.childElementCount <= 1 && e.getClientRects().length);
  const text = e => (e.textContent || '').trim().toLowerCase();
  // The heading that starts with the part, else one holding its last word
  // (its stem: "Alerts" finds "alert", "Zeroing" finds "zero").
  const last = (part.split(' ').filter(w => w.length > 3).pop() || part).replace(/(ing|s)$/, '');
  const hit = all.find(e => text(e).startsWith(part)) || all.find(e => text(e).length < 60 && text(e).includes(last));
  hit?.scrollIntoView({{block: 'start', behavior: 'smooth'}});
}}, 150);"#
    )
}

static WIDE_WATCH: std::sync::atomic::AtomicU32 = std::sync::atomic::AtomicU32::new(0);
/// Whether the window is wide enough for the list beside the open page.
pub(super) fn use_wide() -> Signal<bool> {
    let mut wide = use_signal(|| false);
    let id = use_hook(|| WIDE_WATCH.fetch_add(1, std::sync::atomic::Ordering::Relaxed));
    use_future(move || async move {
        let mut script = document::eval(&format!(
            "const media = window.matchMedia('(min-width:900px)');
             const changed = () => dioxus.send(media.matches);
             window.__gs26SettingsWide{id}?.();
             window.__gs26SettingsWide{id} = () => {{ media.removeEventListener('change', changed); delete window.__gs26SettingsWide{id}; }};
             media.addEventListener('change', changed);
             changed();"
        ));
        while let Ok(value) = script.recv::<bool>().await {
            if *wide.peek() != value {
                wide.set(value);
            }
        }
    });
    use_drop(move || {
        document::eval(&format!("window.__gs26SettingsWide{id}?.()"));
    });
    wide
}

/// The header row: Back (below the first page, on a phone), the path and
/// Close. `crumbs` are the levels above the open page, each with where it
/// goes; `current` names the open page (None: the first page, `title`).
#[derive(Clone, Debug, PartialEq)]
pub(super) struct Crumb {
    pub label: String,
    pub to: Leave,
}

#[component]
pub(super) fn SettingsHeader(
    title: String,
    crumbs: Vec<Crumb>,
    current: Option<String>,
    show_back: bool,
    /// Back is there for Escape and the system Back but not shown (a wide
    /// window, where the list beside the page replaces it).
    #[props(default)]
    back_hidden: bool,
    back_label: String,
    close_label: String,
    on_close: EventHandler<()>,
) -> Element {
    use_hook(|| js_eval(ESCAPE_JS));
    use_hook(|| js_eval(SYSTEM_BACK_JS));
    use_hook(|| *settings_navigation::HEADER_SHOWN.write() = true);
    use_drop(|| {
        js_eval("window.__gs26SettingsBackEnd?.();");
        *settings_navigation::HEADER_SHOWN.write() = false;
    });
    use_effect(use_reactive((&current,), |_| js_eval(SCROLL_TOP_JS)));
    let go = move |leave: Leave| match leave {
        Leave::Back => settings_navigation::go_back(),
        Leave::Root => settings_navigation::go_to_root(),
        Leave::Side => settings_navigation::go_to_side(),
        Leave::Section(section) => settings_navigation::select_section(section),
        Leave::Close => on_close.call(()),
    };
    // With unsaved changes, every way out asks first.
    let leave = move |leave: Leave| {
        if settings_navigation::has_unsaved() {
            *LEAVE_REQUEST.write() = Some(leave);
        } else {
            go(leave);
        }
    };
    let pending = *LEAVE_REQUEST.read();
    rsx! {
        style { {HEADER_CSS} }
        div { class: "gs26-settings-header", "data-settings-header": "",
            if show_back {
                button { r#type: "button", class: "gs-btn gs-btn--ghost", "data-settings-back": "",
                    hidden: back_hidden,
                    "aria-label": "{back_label}", title: "Back", onclick: move |_| leave(Leave::Back),
                    svg { view_box: "0 0 24 24", width: "20", height: "20", "aria-hidden": "true", path { d: "M15 18l-6-6 6-6" } }
                }
            }
            if let Some(current) = current {
                nav { class: "gs26-settings-path", "aria-label": "Breadcrumb",
                    ol {
                        for (crumb_key, crumb) in crate::telemetry_dashboard::list_keys::keyed(crumbs, |c| c.label.clone()) {
                            li { key: "{crumb_key}",
                                button { r#type: "button", onclick: move |_| leave(crumb.to), "{crumb.label}" }
                            }
                        }
                        li { "aria-current": "page", h2 { "{current}" } }
                    }
                }
            } else {
                h1 { "{title}" }
            }
            button { r#type: "button", class: "gs-btn", "data-settings-close": "",
                onclick: move |_| leave(Leave::Close), "{close_label}" }
        }
        if let Some(target) = pending {
            UnsavedDialog {
                names: settings_navigation::UNSAVED.read().iter().cloned().collect::<Vec<_>>().join(", "),
                on_keep: move |_| *LEAVE_REQUEST.write() = None,
                on_discard: move |_| { *LEAVE_REQUEST.write() = None; go(target); },
            }
        }
    }
}

/// Asks before unsaved changes are dropped. Keep editing is the default and
/// takes Enter, Space and Escape; only a pointer discards.
#[component]
fn UnsavedDialog(
    names: String,
    on_keep: EventHandler<()>,
    on_discard: EventHandler<()>,
) -> Element {
    let armed = use_signal(|| false);
    rsx! {
        style { {super::setting_confirm::DIALOG_CSS} }
        div { class: "gs26-setting-confirm-backdrop",
            onkeydown: move |event: KeyboardEvent| {
                match event.key() {
                    Key::Escape | Key::Enter => { event.prevent_default(); on_keep.call(()); }
                    Key::Character(c) if c == " " => { event.prevent_default(); on_keep.call(()); }
                    Key::Tab => event.prevent_default(),
                    _ => {}
                }
            },
            div { class: "gs26-modal gs26-setting-confirm", role: "alertdialog", "aria-modal": "true",
                "aria-labelledby": "gs26-unsaved-title", "data-settings-unsaved": "",
                h2 { id: "gs26-unsaved-title", "Discard unsaved changes?" }
                p { "Not saved: {names}. Leaving this page discards these changes; saved settings stay as they are." }
                div { class: "gs26-setting-confirm-buttons",
                    button { r#type: "button", class: "gs-btn", autofocus: true, "data-settings-keep": "",
                        onmounted: move |event| async move { let _ = event.data().set_focus(true).await; },
                        onclick: move |_| on_keep.call(()), "Keep editing" }
                    super::setting_confirm::PointerConfirm { class: "gs-btn gs-btn--danger".to_string(), test_id: "settings-discard".to_string(),
                        armed, on_confirm: move |_| on_discard.call(()), "Discard changes" }
                }
            }
        }
    }
}
