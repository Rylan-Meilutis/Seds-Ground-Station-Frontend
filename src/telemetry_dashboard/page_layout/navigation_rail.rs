//! Navigation shared by the operational views; every item comes from the live layout.
use dioxus::prelude::*;
#[derive(Clone, PartialEq)]
pub(in crate::telemetry_dashboard) struct NavigationItem {
    pub id: String,
    pub label: String,
}
pub(in crate::telemetry_dashboard) static SIDEBAR_NAVIGATION: GlobalSignal<bool> =
    Signal::global(|| super::persist::get_string("navigation-style").as_deref() != Some("tabs"));
const COLUMN_COLLAPSED_KEY: &str = "navigation-rail-collapsed";

/// The sidebar's two independent states; CSS decides by width which applies.
#[derive(Clone, Copy, PartialEq)]
pub(in crate::telemetry_dashboard) struct SidebarState {
    /// The pop-out over the page, up to 900 px wide. Always starts closed and is
    /// never saved. Only the header button opens it.
    popout_open: Signal<bool>,
    /// The column beside the page, above 900 px. Saved; only its own toggles
    /// change it, never choosing a page.
    column_collapsed: Signal<bool>,
}

pub(in crate::telemetry_dashboard) fn use_sidebar_state() -> SidebarState {
    SidebarState {
        popout_open: use_signal(|| false),
        column_collapsed: use_signal(|| {
            super::persist::get_string(COLUMN_COLLAPSED_KEY).as_deref() != Some("false")
        }),
    }
}

impl SidebarState {
    pub fn popout_open(&self) -> bool {
        *self.popout_open.read()
    }
    pub fn column_collapsed(&self) -> bool {
        *self.column_collapsed.read()
    }
    /// Returns whether the pop-out is open now.
    pub fn toggle_popout(mut self) -> bool {
        let open = !*self.popout_open.peek();
        self.popout_open.set(open);
        open
    }
    /// Closes the pop-out in the caller's event, so the same render that shows a
    /// chosen page removes the panel. It asks the web view nothing: an answer
    /// can be late or lost, and the panel would stay over the page.
    pub fn close_popout(mut self) {
        if *self.popout_open.peek() {
            self.popout_open.set(false);
        }
    }
    /// Returns whether the column is compact now.
    pub fn toggle_column(mut self) -> bool {
        let collapsed = !*self.column_collapsed.peek();
        self.column_collapsed.set(collapsed);
        super::persist::set_string(
            COLUMN_COLLAPSED_KEY,
            if collapsed { "true" } else { "false" },
        );
        collapsed
    }
}

/// A phone's navigation pop-out while it is open: Escape, the browser's back
/// and Android's back button or gesture close it. Opening pushes one history
/// entry (same URL, marked state); the Android shell's back (`WryActivity`
/// `onKeyDown`: `canGoBack` -> `goBack`) and a browser's back pop it, which
/// dismisses it. Closing any other way pops that entry again so the
/// history never grows. Focus moves to the current page's link on open, stays
/// inside the panel (with its toggle and the header's safety controls, such as
/// ABORT, which stay tappable above the veil) on Tab, and returns to the toggle
/// on close. Above 900 px wide the sidebar is a column: crossing that width
/// closes the pop-out. The left-edge swipe (docs/edge-swipe-back.md) is a Back too.
const POPOUT_JS: &str = r#"
window.__gs26NavPopoutEnd?.('replaced');
const MARK = 'gs26NavPopout';
const phone = window.matchMedia('(max-width:900px)');
const ours = () => !!(history.state && history.state[MARK] === true);
const toggle = () => document.querySelector('.gs26-mobile-sidebar-toggle');
const veil = () => document.querySelector('.gs26-navigation-backdrop');
let done = false, active = false;
const safety = () => document.querySelectorAll('[data-safety-control]:not([disabled])');
const items = rail => [toggle(), ...safety(), ...rail.querySelectorAll('a[href],button:not([disabled])')].filter(e => e && e.getClientRects().length);
const onPop = () => { if (active && !ours()) end('dismiss'); };
const onKey = e => {
  const rail = document.getElementById('gs26-sidebar-navigation');
  if (!active || !rail) return;
  if (e.key === 'Escape' || e.key === 'Esc') { e.preventDefault(); e.stopPropagation(); end('dismiss'); return; }
  if (e.key !== 'Tab') return;
  const list = items(rail);
  if (!list.length) return;
  // The toggle sits in the header, outside the panel in document order, so
  // step through [toggle, ...panel] explicitly and wrap at either end.
  const at = list.indexOf(document.activeElement), n = list.length;
  e.preventDefault();
  list[at < 0 ? (e.shiftKey ? n - 1 : 0) : (at + (e.shiftKey ? n - 1 : 1)) % n].focus();
};
const popEntry = () => {
  if (!ours()) return;
  window.__gs26NavBack = new Promise(resolve => {
    const finish = event => {
      removeEventListener('popstate', finish);
      clearTimeout(timer);
      window.__gs26NavBack = null;
      // Apply any new tab to the dashboard's own history entry.
      if (event && !ours()) window.dispatchEvent(new Event('gs26NavRestored'));
      resolve();
    };
    const timer = setTimeout(finish, 800);
    addEventListener('popstate', finish);
  });
  history.back();
};
const begin = async () => {
  if (window.__gs26NavBack) await window.__gs26NavBack;
  if (done || active) return;
  // Turned wide while opening: close, once the veil is in the document.
  for (let i = 0; i < 60 && !phone.matches && !done && !veil(); i++) await new Promise(requestAnimationFrame);
  if (done) return;
  if (!phone.matches) { end('dismiss'); return; }
  active = true;
  if (!ours()) history.pushState({ [MARK]: true }, '', location.href);
  addEventListener('popstate', onPop);
  document.addEventListener('keydown', onKey, true);
  const rail = document.getElementById('gs26-sidebar-navigation');
  const target = rail?.querySelector('nav a[aria-current="page"]') || rail?.querySelector('a[href]');
  target?.focus({ preventScroll: true });
};
const release = refocus => {
  if (!active) return;
  active = false;
  removeEventListener('popstate', onPop);
  document.removeEventListener('keydown', onKey, true);
  const rail = document.getElementById('gs26-sidebar-navigation');
  const at = document.activeElement;
  if (refocus && (!at || at === document.body || rail?.contains(at))) toggle()?.focus({ preventScroll: true });
};
const onMedia = () => { if (!phone.matches) { release(false); end('dismiss'); } };
function end(reason) {
  if (done) return;
  done = true;
  phone.removeEventListener('change', onMedia);
  if (window.__gs26NavPopoutEnd === end) delete window.__gs26NavPopoutEnd;
  if (reason !== 'replaced') { release(true); popEntry(); }
  // Closes through the veil's own click, as a tap outside does: a message to the
  // waiting Rust task can be lost, and the panel would stay open.
  if (reason === 'dismiss') veil()?.click();
}
window.__gs26NavPopoutEnd = end;
phone.addEventListener('change', onMedia);
begin();
"#;

/// Ends the open pop-out's session (`POPOUT_JS`) when Rust closed the panel.
fn end_popout_session() {
    document::eval("window.__gs26NavPopoutEnd?.('closed');");
}

/// The drawer sets focus without scrolling the page. A shorter sidebar can
/// also clip a link that already has focus. Move only the page list in either case.
fn reveal_keyboard_focused_link() {
    document::eval(
        r#"
        const link = document.querySelector('#gs26-sidebar-navigation nav a:focus-visible');
        if (link && document.documentElement.dataset.gsInput !== 'pointer') {
            const list = link.closest('nav');
            const viewport = list.getBoundingClientRect();
            const row = link.getBoundingClientRect();
            if (viewport.height > 0) {
                if (row.top < viewport.top || row.height > viewport.height) {
                    list.scrollTop += row.top - viewport.top;
                } else if (row.bottom > viewport.bottom) {
                    list.scrollTop += row.bottom - viewport.bottom;
                }
            }
        }
        "#,
    );
}

/// The sidebar's sections, in display order.
pub(in crate::telemetry_dashboard) const GROUPS: [&str; 5] = [
    "Mission",
    "Telemetry",
    "Collaboration",
    "Activity",
    "Management",
];
pub(in crate::telemetry_dashboard) fn group(id: &str) -> &'static str {
    match id {
        "state" | "actions" | "mission" | "map" | "replay" | "checklists" | "simulator"
        | "flightforge" => "Mission",
        "data" | "connection-status" | "detailed" | "network-topology" | "sequence-history" => {
            "Telemetry"
        }
        "crew-voice" | "media" | "stream-manager" => "Collaboration",
        "messages" | "notifications" | "warnings" | "errors" => "Activity",
        _ => "Management",
    }
}
/// A station can name the built-in page FlightForge while keeping the
/// simulator route. Only the artwork follows that name. Never use the
/// icon key for navigation, saved layouts or permission checks.
fn icon_key<'a>(id: &'a str, label: &str) -> &'a str {
    if id == "simulator" && label.trim().eq_ignore_ascii_case("FlightForge") {
        "flightforge"
    } else {
        id
    }
}

pub(super) fn entry_icon(id: &str, label: &str) -> &'static str {
    icon(icon_key(id, label))
}

/// Shared by the page title, the phone's current tab and the tab picker.
pub(in crate::telemetry_dashboard) fn tab_caption(
    layout: &super::layout::LayoutConfig,
    tab: super::MainTab,
) -> Element {
    let label = super::main_tab_label(layout, tab);
    let key = icon_key(super::main_tab_to_str(tab), &label);
    rsx! {
        if matches!(key, "simulator" | "flightforge") {
            svg { view_box: "0 0 24 24", "aria-hidden": "true", "data-simulator-icon": key,
                path { d: icon(key) }
            }
        }
        "{label}"
    }
}

pub(super) fn icon(id: &str) -> &'static str {
    match id {
        "checklists" => "M9 4h11v17H4V4h3 M9 2h6v4H9z M7 11l2 2 3-4 M14 11h3 M7 17h10",
        "state" => "M3 3h7v7H3z M14 3h7v7h-7z M3 14h7v7H3z M14 14h7v7h-7z",
        "map" => "M3 5l6-2 6 2 6-2v16l-6 2-6-2-6 2z M9 3v16 M15 5v16",
        "data" => "M3 3v18h18 M5 16l4-7 4 5 6-9",
        "actions" => "M4 6h16 M4 12h16 M4 18h16 M8 3v6 M16 9v6 M10 15v6",
        "crew-voice" => {
            "M9 5a3 3 0 0 1 6 0v7a3 3 0 0 1-6 0z M6 10v2a6 6 0 0 0 12 0v-2 M12 18v4 M8 22h8"
        }
        "media" => "M3 5h13v14H3z M16 9l5-3v12l-5-3",
        "network-topology" => "M3 3h6v6H3z M15 15h6v6h-6z M15 3h6v6h-6z M9 6h6 M6 9v9h9",
        "detailed" => "M12 3l9 5v8l-9 5-9-5V8z M12 11v6 M12 7v1",
        "warnings" => "M12 3l10 18H2z M12 9v5 M12 17v1",
        "mission" => "M12 2l4 7 6 3-6 3-4 7-4-7-6-3 6-3z M12 8v8 M8 12h8",
        "stream-manager" => "M3 4h18v12H3z M8 21h8 M12 16v5 M6 8h4 M14 8h4 M6 12h12",
        "connection-status" => {
            "M3 9a14 14 0 0 1 18 0 M6 13a9 9 0 0 1 12 0 M9 17a4 4 0 0 1 6 0 M12 21h.01"
        }
        "errors" => "M8 2h8l6 6v8l-6 6H8l-6-6V8z M12 7v6 M12 17h.01",
        "notifications" => "M5 17h14l-2-3V9a5 5 0 0 0-10 0v5z M10 21h4",
        "messages" => "M3 3h18v14H8l-5 4z M7 7h10 M7 11h7",
        "calibration" => "M4 4l16 16 M3 8l5-5 M7 12l5-5 M11 16l5-5 M15 20l5-5",
        "firmware-update" => "M8 3h8v5h5v8h-5v5H8v-5H3V8h5z M12 16V8 M9 11l3-3 3 3",
        "data-export" => "M4 3h10l6 6v12H4z M14 3v6h6 M12 11v7 M9 15l3 3 3-3",
        "sequence-history" => "M3 12a9 9 0 1 0 3-6.7 M3 4v5h5 M12 7v5l3 3",
        "replay" => "M9 16l-4 3 1-6 M15 16l4 3-1-6 M9 16h6V8l-3-6-3 6z M10 20v2 M14 20v2",
        "live-diagrams" => "M4 3h6v9H4z M7 12v6h6 M13 14l4 4-4 4z M21 14l-4 4 4 4z",
        "raw-streams" => "M4 4h16v16H4z M7 8l3 3-3 3 M12 15h5",
        "flight-review" => "M3 20C7 4 16 4 21 18 M3 20h18 M12 8v5 M10 11l2 2 2-2",
        // The existing menu icon in icons/menu/flightforge.svg.
        "flightforge" => {
            "M17.37 1.25C17.97 3.8 17.4 5.57 16.41 7.08L14.44 10.09L14.9 13.02L13.91 14.53L6.56 9.7L7.55 8.19L10.43 7.45L12.4 4.44C13.39 2.94 14.8 1.71 17.37 1.25ZM2.75 17.25H21.25C20.2 19.4 17.4 19.6 15.2 19.8L16.5 22.25H7.5L8.8 19.8H2.75ZM6.6 14.3L7.6 12.8"
        }
        "simulator" => {
            "M9 3h6 M10 3v6l-6 10a1.5 1.5 0 0 0 1.3 2h13.4a1.5 1.5 0 0 0 1.3-2l-6-10V3 M7 15h10"
        }
        _ => "M4 5h16v14H4z M8 9h8 M8 13h8 M8 17h5",
    }
}
#[component]
pub(in crate::telemetry_dashboard) fn NavigationRail(
    items: Vec<NavigationItem>,
    active: String,
    title: String,
    on_navigate: EventHandler<String>,
    on_settings: EventHandler<()>,
    sidebar: SidebarState,
    warning_alert: bool,
    error_alert: bool,
    error_review_description: Option<String>,
    pending_outage_reviews: usize,
) -> Element {
    let session = use_hook(try_consume_context::<crate::app::session_view::SessionView>);
    let collapsed = sidebar.column_collapsed();
    let popout_open = sidebar.popout_open();
    use_effect(move || {
        if !sidebar.popout_open() {
            end_popout_session();
            return;
        }
        document::eval(POPOUT_JS);
    });
    use_drop(end_popout_session);
    rsx! {
     // Phone pop-out only (CSS hides it otherwise). It takes the whole tap
     // outside the panel, pointerdown through click, so nothing under it is
     // activated; it closes on the click, after the sequence has ended.
     if popout_open {
      div {class:"gs26-navigation-backdrop","aria-hidden":"true",onclick:move |_|sidebar.close_popout()}
     }
     aside {id:"gs26-sidebar-navigation",class:"gs26-navigation-rail","aria-label":"{title} pages", "data-collapsed":collapsed.to_string(),"data-popout":if popout_open {"open"}else{"closed"},
      button {class:"gs26-rail-toggle",title:if collapsed {"Expand sidebar"}else{"Collapse sidebar"},"aria-label":if collapsed {"Expand sidebar"}else{"Collapse sidebar"},"aria-expanded":(!collapsed).to_string(),onclick:move |_|{sidebar.toggle_column();},
       svg {view_box:"0 0 24 24","aria-hidden":"true",path {d:if collapsed {"M9 5l7 7-7 7"}else{"M15 5l-7 7 7 7"}}}
      }
      nav {"aria-label":"Mission navigation",onfocusin:move |_|reveal_keyboard_focused_link(),onresize:move |_|reveal_keyboard_focused_link(),
       for category in GROUPS {
        if items.iter().any(|item|group(&item.id)==category) {
         div {class:"gs26-navigation-group",p {"{category}"}
          for item in items.iter().filter(|item|group(&item.id)==category) {
           NavigationLink {item:item.clone(),active:active.clone(),on_navigate:move |id|{sidebar.close_popout();on_navigate.call(id);},warning_alert,error_alert,error_review_description:error_review_description.clone(),pending_outage_reviews}
          }
         }
        }
       }
      }
      footer {
       if let Some(view) = session {
        {
            let label = if view.signed_in() { "Account" } else { "Sign in" };
            rsx! {
                a {href:"#", title:label, "aria-label":label, "aria-expanded":(view.account_open)().to_string(),
                    onclick:move |e| {e.prevent_default();sidebar.close_popout();view.open_account();},
                    svg {view_box:"0 0 24 24","aria-hidden":"true",
                        circle {cx:"12", cy:"7", r:"4"}
                        path {d:"M4 21v-2a8 6 0 0 1 16 0v2"}
                    }
                    span {"{label}"}
                }
            }
        }
       }
       a {href:"#","data-desktop-settings":"",onclick:move|e|{e.prevent_default();sidebar.close_popout();on_settings.call(());},title:"Settings","aria-label":"Settings",svg {view_box:"0 0 24 24","aria-hidden":"true",path {d:"M12 8a4 4 0 1 0 0 8 4 4 0 0 0 0-8 M9 3h6l1 3 3 1 2 5-2 5-3 1-1 3H9l-1-3-3-1-2-5 2-5 3-1z"}} span {"Settings"}}
      }
     }
    }
}

/// The header's sidebar buttons. Each changes one of the two states and CSS shows
/// at most one: up to 900 px the pop-out's, from there to 1199 px the column's
/// (above that the column has only its own toggle).
#[component]
pub(in crate::telemetry_dashboard) fn SidebarHeaderButtons(
    sidebar: SidebarState,
    /// The pages were just shown.
    on_show: EventHandler<()>,
) -> Element {
    let button = |class: &'static str, shown: bool, toggle: fn(SidebarState) -> bool| {
        rsx! {
            button {class,"aria-controls":"gs26-sidebar-navigation",title:if shown {"Hide pages"}else{"Show pages"},"aria-label":if shown {"Hide navigation sidebar"}else{"Show navigation sidebar"},"aria-expanded":shown.to_string(),onclick:move |_|if toggle(sidebar) {on_show.call(())},
             svg {view_box:"0 0 24 24","aria-hidden":"true",path {d:"M3 4h18v16H3z M9 4v16 M5 8h2 M5 12h2 M5 16h2"}}
            }
        }
    };
    rsx! {
        {button("gs26-mobile-sidebar-toggle", sidebar.popout_open(), SidebarState::toggle_popout)}
        {button("gs26-column-sidebar-toggle", !sidebar.column_collapsed(), |sidebar| !sidebar.toggle_column())}
    }
}

#[component]
fn NavigationLink(
    item: NavigationItem,
    active: String,
    on_navigate: EventHandler<String>,
    warning_alert: bool,
    error_alert: bool,
    error_review_description: Option<String>,
    pending_outage_reviews: usize,
) -> Element {
    let id = item.id.clone();
    let review = (id == "errors")
        .then_some(error_review_description)
        .flatten();
    rsx! {
        a {href:if item.id=="replay" {"/dashboard?tab=replay"}else{"#"},"data-desktop-page":"",title:review.clone().unwrap_or_else(||item.label.clone()),"aria-description":review.clone(),"aria-label":item.label.clone(),"data-alert":if item.id=="warnings" && warning_alert {"warning"}else if item.id=="errors" && error_alert {"error"}else{"none"},"aria-current":if active==id {"page"}else{"false"},onclick:move |e|{e.prevent_default();on_navigate.call(id.clone());},
         svg {view_box:"0 0 24 24", role:review.as_ref().map(|_|"img"),"aria-hidden":review.is_none().then_some("true"),"aria-label":review.clone(),"data-error-attention-icon":(item.id=="errors").then_some("true"),path {d:entry_icon(&item.id, &item.label)}}
         if item.id=="errors" {super::errors_tab::OutageReviewCount {count:pending_outage_reviews}}
         span {"{item.label}"}
        }
    }
}

#[cfg(test)]
mod tests {
    use super::super::{MainTab, main_tab_to_str};
    use super::{POPOUT_JS, entry_icon, icon, icon_key};

    #[test]
    fn station_branded_page_keeps_its_route_but_uses_the_approved_mark() {
        let route = main_tab_to_str(MainTab::Simulator);
        assert_eq!(route, "simulator");
        let mark = include_str!("../../../icons/menu/flightforge.svg");
        let path = mark
            .split_once("<path d=\"")
            .unwrap()
            .1
            .split_once('"')
            .unwrap()
            .0;
        assert_eq!(entry_icon(route, "FlightForge"), path);
        assert_eq!(entry_icon(route, "  flightforge  "), path);
        assert_eq!(entry_icon("flightforge", "FlightForge"), path);
        for label in ["", "Simulator", "Simulateur", "FlightForge unavailable"] {
            assert_eq!(entry_icon(route, label), icon("simulator"));
        }
        assert_eq!(icon_key("data", "FlightForge"), "data");
    }

    /// Back on Android is the WebView's `goBack`, so the open pop-out must own
    /// one history entry that back pops and every other close removes.
    #[test]
    fn popout_owns_one_history_entry_and_closes_on_escape_and_back() {
        for needle in [
            "history.pushState({ [MARK]: true }, '', location.href)",
            "addEventListener('popstate', onPop)",
            "window.dispatchEvent(new Event('gs26NavRestored'))",
            "history.back();",
            "e.key === 'Escape'",
            "if (reason === 'dismiss') veil()?.click();",
            "window.matchMedia('(max-width:900px)')",
        ] {
            assert!(POPOUT_JS.contains(needle), "{needle}");
        }
        assert!(
            !POPOUT_JS.contains("dioxus."),
            "closing must not depend on a message"
        );
        let css = include_str!("navigation_rail.css");
        assert!(css.contains(".gs26-navigation-backdrop{display:none}"));
        assert!(css.contains(":has([data-safety-control]){position:relative;z-index:2310"));
    }

    /// Choosing a page must not wait for the web view: an answer can be late or
    /// lost, and the panel would stay over the page.
    #[test]
    fn closing_the_popout_asks_the_web_view_nothing() {
        let source = include_str!("navigation_rail.rs");
        let state = &source[source.find("impl SidebarState").unwrap()..];
        let state = &state[..state.find("\n}\n").unwrap()];
        for needle in ["eval(", "spawn(", "await"] {
            assert!(!state.contains(needle), "{needle}");
        }
        assert_eq!(
            state.matches("set_string").count(),
            1,
            "only the column is saved"
        );
    }

    /// Every tab in turn; adding a tab without extending this fails to compile.
    fn next(tab: MainTab) -> Option<MainTab> {
        Some(match tab {
            MainTab::Checklists => MainTab::State,
            MainTab::State => MainTab::ConnectionStatus,
            MainTab::ConnectionStatus => MainTab::Detailed,
            MainTab::Detailed => MainTab::NetworkTopology,
            MainTab::NetworkTopology => MainTab::Map,
            MainTab::Map => MainTab::Actions,
            MainTab::Actions => MainTab::FirmwareUpdate,
            MainTab::FirmwareUpdate => MainTab::Calibration,
            MainTab::Calibration => MainTab::Mission,
            MainTab::Mission => MainTab::VoiceChat,
            MainTab::VoiceChat => MainTab::StreamManager,
            MainTab::StreamManager => MainTab::Media,
            MainTab::Media => MainTab::Vehicle,
            MainTab::Vehicle => MainTab::Messages,
            MainTab::Messages => MainTab::Notifications,
            MainTab::Notifications => MainTab::Warnings,
            MainTab::Warnings => MainTab::Errors,
            MainTab::Errors => MainTab::Data,
            MainTab::Data => MainTab::DataExport,
            MainTab::DataExport => MainTab::SequenceHistory,
            MainTab::SequenceHistory => MainTab::LiveDiagrams,
            MainTab::LiveDiagrams => MainTab::RawStreams,
            MainTab::RawStreams => MainTab::FlightReview,
            MainTab::FlightReview => MainTab::Simulator,
            MainTab::Simulator => MainTab::FlightForge,
            MainTab::FlightForge => return None,
        })
    }

    #[test]
    fn every_tab_has_its_own_icon() {
        let mut seen = std::collections::HashMap::new();
        let mut tab = Some(MainTab::Checklists);
        while let Some(current) = tab {
            let id = main_tab_to_str(current);
            assert_ne!(icon(id), icon("no such tab"), "{id} uses the fallback icon");
            if let Some(other) = seen.insert(icon(id), id) {
                panic!("{id} and {other} share an icon");
            }
            tab = next(current);
        }
        assert_eq!(seen.len(), 26);
    }
}
