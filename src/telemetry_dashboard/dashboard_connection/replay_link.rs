//! A link into the existing dashboard. Keep the dashboard router, login
//! and permission checks, including the user's choice of hidden pages.
use super::{MainTab, canonical_page_id};
use dioxus::prelude::*;
use std::{cell::Cell, rc::Rc};
use wasm_bindgen::{JsCast, closure::Closure};

thread_local! {
    static ENTRY: std::cell::Cell<Option<web_sys::Url>> = const { std::cell::Cell::new(None) };
}

/// The router knows the dashboard path but drops its tab query and fragment.
/// Retain a Replay bookmark for a single mount, entirely in this document.
pub(crate) fn remember_replay_link() {
    if let Some(url) = dashboard_url()
        && (requested(&url) || url.search_params().has("replay"))
    {
        ENTRY.with(|entry| entry.set(Some(url)));
    }
}

fn requested(url: &web_sys::Url) -> bool {
    url.search_params()
        .get("tab")
        .as_deref()
        .map_or_else(|| is_replay(url.hash().trim_start_matches('#')), is_replay)
}

fn dashboard_url() -> Option<web_sys::Url> {
    let url = web_sys::Url::new(&web_sys::window()?.location().href().ok()?).ok()?;
    matches!(url.pathname().as_str(), "/" | "/dashboard").then_some(url)
}

fn is_replay(id: &str) -> bool {
    canonical_page_id(id.trim_start_matches('/')) == "replay"
}

fn update_link(url: &web_sys::Url, replay: bool) {
    let params = url.search_params();
    let tab = params.get("tab");
    if tab.as_deref().is_some_and(|value| !is_replay(value)) {
        return;
    }
    if replay {
        url.set_pathname("/dashboard");
        params.set("tab", "replay");
    } else {
        params.delete("tab");
    }
    if is_replay(url.hash().trim_start_matches('#')) {
        url.set_hash("");
    }
    let Some(window) = web_sys::window() else {
        return;
    };
    if let Ok(history) = window.history()
        && let Ok(state) = history.state()
        && window.location().href().ok().as_ref() != Some(&url.href())
    {
        // Keep the router's state and the phone sidebar's Back entry.
        let _ = history.replace_state_with_url(&state, "", Some(&url.href()));
    }
}

/// Closing the phone drawer removes its temporary history entry. When the
/// browser finishes that Back operation, apply the selected tab to the entry
/// underneath it. Read a plain cell because the event is outside Dioxus.
fn use_drawer_link(selected: Rc<Cell<bool>>) {
    let callback = use_hook(move || {
        let callback = Rc::new(Closure::<dyn FnMut()>::new(move || {
            if let Some(url) = dashboard_url() {
                update_link(&url, selected.get());
            }
        }));
        if let Some(window) = web_sys::window() {
            let _ = window.add_event_listener_with_callback(
                "gs26NavRestored",
                callback.as_ref().as_ref().unchecked_ref(),
            );
        }
        callback
    });
    use_drop(move || {
        if let Some(window) = web_sys::window() {
            let _ = window.remove_event_listener_with_callback(
                "gs26NavRestored",
                callback.as_ref().as_ref().unchecked_ref(),
            );
        }
    });
}

pub(in crate::telemetry_dashboard) fn use_link(
    mut active: Signal<MainTab>,
    visible: Memo<Vec<MainTab>>,
) {
    use_hook(|| {
        if let Some(entry) = ENTRY.with(std::cell::Cell::take)
            && dashboard_url().is_some()
        {
            update_link(&entry, true);
        }
    });
    let mut first = use_signal(|| true);
    let was_open = use_hook(|| Rc::new(Cell::new(false)));
    use_drawer_link(was_open.clone());
    use_effect(move || {
        let pages = visible();
        let current = active();
        if pages.is_empty() {
            return;
        }
        let Some(url) = dashboard_url() else { return };
        if *first.peek() {
            first.set(false);
            if requested(&url) && pages.contains(&MainTab::Vehicle) {
                update_link(&url, true);
                was_open.set(true);
                if current != MainTab::Vehicle {
                    active.set(MainTab::Vehicle);
                }
                return;
            }
        }
        let open = current == MainTab::Vehicle && pages.contains(&current);
        if open != was_open.get() {
            was_open.set(open);
            update_link(&url, open);
        }
    });
}
