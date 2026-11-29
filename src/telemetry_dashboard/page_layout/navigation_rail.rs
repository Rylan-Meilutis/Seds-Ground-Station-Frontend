//! Navigation shared by the operational views; every item comes from the live layout.
use dioxus::prelude::*;
#[derive(Clone, PartialEq)]
pub(in crate::telemetry_dashboard) struct NavigationItem {
    pub id: String,
    pub label: String,
}
pub(in crate::telemetry_dashboard) static SIDEBAR_NAVIGATION: GlobalSignal<bool> =
    Signal::global(|| super::persist::get_string("navigation-style").as_deref() != Some("tabs"));
/// Close a phone's full navigation panel after choosing a destination. Desktop
/// navigation keeps its current expanded/compact state and saved preference.
pub(in crate::telemetry_dashboard) fn close_after_mobile_selection(mut collapsed: Signal<bool>) {
    spawn(async move {
        if document::eval("return window.matchMedia('(max-width:900px)').matches;")
            .join::<bool>()
            .await
            .unwrap_or(false)
        {
            collapsed.set(true);
        }
    });
}

/// The More menu's sections, in display order.
pub(in crate::telemetry_dashboard) const GROUPS: [&str; 5] = [
    "Mission",
    "Telemetry",
    "Collaboration",
    "Activity",
    "Management",
];
/// Whether More is open in the sidebar (remembered on this device). Closed
/// until the viewer opens it, so the sidebar starts with the top-bar pages.
pub(super) static MORE_OPEN: GlobalSignal<bool> = Signal::global(|| {
    super::persist::get_string("navigation-more-open").as_deref() == Some("true")
});
fn set_more_open(open: bool) {
    super::persist::set_string("navigation-more-open", if open { "true" } else { "false" });
    *MORE_OPEN.write() = open;
}
pub(in crate::telemetry_dashboard) fn group(id: &str) -> &'static str {
    match id {
        "state" | "actions" | "mission" | "map" | "vehicle" | "checklists" => "Mission",
        "data" | "connection-status" | "detailed" | "network-topology" | "sequence-history" => {
            "Telemetry"
        }
        "crew-voice" | "media" | "stream-manager" => "Collaboration",
        "messages" | "notifications" | "warnings" | "errors" => "Activity",
        _ => "Management",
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
        "vehicle" => "M9 16l-4 3 1-6 M15 16l4 3-1-6 M9 16h6V8l-3-6-3 6z M10 20v2 M14 20v2",
        "live-diagrams" => "M4 3h6v9H4z M7 12v6h6 M13 14l4 4-4 4z M21 14l-4 4 4 4z",
        "raw-streams" => "M4 4h16v16H4z M7 8l3 3-3 3 M12 15h5",
        "flight-review" => "M3 20C7 4 16 4 21 18 M3 20h18 M12 8v5 M10 11l2 2 2-2",
        _ => "M4 5h16v14H4z M8 9h8 M8 13h8 M8 17h5",
    }
}
#[component]
pub(in crate::telemetry_dashboard) fn NavigationRail(
    items: Vec<NavigationItem>,
    more: Vec<NavigationItem>,
    active: String,
    title: String,
    on_navigate: EventHandler<String>,
    on_settings: EventHandler<()>,
    collapsed: bool,
    on_toggle: EventHandler<()>,
    warning_alert: bool,
    error_alert: bool,
) -> Element {
    rsx! {
     aside {id:"gs26-sidebar-navigation",class:"gs26-navigation-rail","aria-label":"{title} pages", "data-collapsed":collapsed.to_string(),
      button {class:"gs26-rail-toggle",title:if collapsed {"Expand sidebar"}else{"Collapse sidebar"},"aria-label":if collapsed {"Expand sidebar"}else{"Collapse sidebar"},"aria-expanded":(!collapsed).to_string(),onclick:move |_|on_toggle.call(()),
       svg {view_box:"0 0 24 24","aria-hidden":"true",path {d:if collapsed {"M9 5l7 7-7 7"}else{"M15 5l-7 7 7 7"}}}
      }
      nav {"aria-label":"Mission navigation",
       div {class:"gs26-navigation-group gs26-navigation-primary",
        for item in items.iter() { NavigationLink {item:item.clone(),active:active.clone(),on_navigate,warning_alert,error_alert} }
       }
       if !more.is_empty() {
        {
         let more_has_active = more.iter().any(|item| item.id == active);
         let open = *MORE_OPEN.read() || more_has_active;
         let more_alert = (warning_alert && more.iter().any(|item| item.id == "warnings")) || (error_alert && more.iter().any(|item| item.id == "errors"));
         rsx! {
          button {r#type:"button",class:"gs26-navigation-more","aria-expanded":open.to_string(),"aria-controls":"gs26-navigation-more-list",title:"More pages",
           "data-alert":if more_alert && !open { if error_alert { "error" } else { "warning" } } else { "none" },
           onclick:move |_| set_more_open(!open),
           svg {view_box:"0 0 24 24","aria-hidden":"true",path {d:"M5 12h.01 M12 12h.01 M19 12h.01"}}
           span {"More"}
           i {"aria-hidden":"true", if open {"▴"} else {"▾"}}
          }
          // Kept in the page while closed (hidden), so links to these pages
          // still exist for deep links and scripts.
          div {id:"gs26-navigation-more-list",hidden:!open,
           for category in GROUPS {
            if more.iter().any(|item|group(&item.id)==category) {
             div {class:"gs26-navigation-group",p {"{category}"}
              for item in more.iter().filter(|item|group(&item.id)==category) {
               NavigationLink {item:item.clone(),active:active.clone(),on_navigate,warning_alert,error_alert}
              }
             }
            }
           }
          }
         }
        }
       }
      }
      footer {
       a {href:"#",onclick:move|e|{e.prevent_default();on_settings.call(());},title:"Settings","aria-label":"Settings",svg {view_box:"0 0 24 24","aria-hidden":"true",path {d:"M12 8a4 4 0 1 0 0 8 4 4 0 0 0 0-8 M9 3h6l1 3 3 1 2 5-2 5-3 1-1 3H9l-1-3-3-1-2-5 2-5 3-1z"}} span {"Settings"}}
      }
     }
    }
}

#[component]
fn NavigationLink(
    item: NavigationItem,
    active: String,
    on_navigate: EventHandler<String>,
    warning_alert: bool,
    error_alert: bool,
) -> Element {
    let id = item.id.clone();
    rsx! {
        a {href:"#",title:item.label.clone(),"aria-label":item.label.clone(),"data-alert":if item.id=="warnings" && warning_alert {"warning"}else if item.id=="errors" && error_alert {"error"}else{"none"},"aria-current":if active==id {"page"}else{"false"},onclick:move |e|{e.prevent_default();on_navigate.call(id.clone());},
         svg {view_box:"0 0 24 24","aria-hidden":"true",path {d:icon(&item.id)}} span {"{item.label}"}
        }
    }
}

#[cfg(test)]
mod tests {
    use super::super::{_main_tab_to_str, MainTab};
    use super::icon;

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
            MainTab::FlightReview => return None,
        })
    }

    #[test]
    fn every_tab_has_its_own_icon() {
        let mut seen = std::collections::HashMap::new();
        let mut tab = Some(MainTab::Checklists);
        while let Some(current) = tab {
            let id = _main_tab_to_str(current);
            assert_ne!(icon(id), icon("no such tab"), "{id} uses the fallback icon");
            if let Some(other) = seen.insert(icon(id), id) {
                panic!("{id} and {other} share an icon");
            }
            tab = next(current);
        }
        assert_eq!(seen.len(), 24);
    }
}
