//! The one mechanism for collapsible sections: every `<details>` disclosure
//! and Show/Hide section in the app remembers whether it is open, across
//! leaving and reopening its page and across app relaunch.
//!
//! Each section has a stable, explicit id (`page.section`, plus an item id
//! for per-item disclosures such as one archived fire). The state is this
//! device's presentation choice, so it is kept per section id, not per
//! station or operator; the Actions sections keep their own per-operator,
//! per-mode store (`action_sections`). Values live in `persist` (browser
//! `localStorage` on the web, the app's `storage.json` in the native apps)
//! under `gs26_section_open_v1.<id>`, as `"1"` (open) or `"0"` (closed). No
//! stored value means the section's default.
//!
//! Presentation only: nothing here gates a command, and nothing safety-critical
//! (Abort, a warning, a lockout) may sit inside a section that can stay
//! closed. `tests/test_remembered_sections.py` checks that every disclosure in
//! `src/` goes through this module.
use dioxus::prelude::*;
use std::cell::RefCell;
use std::collections::HashMap;

use super::persist;

pub(crate) const STORAGE_PREFIX: &str = "gs26_section_open_v1.";

/// Bumped on every change, so every view of a section (the same section can
/// show in two places) re-renders with the new state.
static REVISION: GlobalSignal<u64> = Signal::global(|| 0);

thread_local! {
    /// Stored values already read, tagged with the `persist` generation they
    /// were read in (a reset or the offline scratch overlay starts a new one).
    static CACHE: RefCell<(u64, HashMap<String, Option<bool>>)> =
        RefCell::new((u64::MAX, HashMap::new()));
}

/// The storage key of section `id`. Ids are written in code (`page.section`
/// or `page.section.<item>`); anything outside `[A-Za-z0-9._:-]` (an item id
/// from the station) becomes `_`, so a key is always one plain token.
pub(crate) fn storage_key(id: &str) -> String {
    let clean: String = id
        .trim()
        .chars()
        .map(|c| {
            if c.is_ascii_alphanumeric() || matches!(c, '.' | '_' | ':' | '-') {
                c
            } else {
                '_'
            }
        })
        .collect();
    format!("{STORAGE_PREFIX}{clean}")
}

/// A stored value; anything unreadable means "no choice" (the default).
pub(crate) fn decode(raw: Option<&str>) -> Option<bool> {
    match raw.map(str::trim)? {
        "1" | "true" | "open" => Some(true),
        "0" | "false" | "closed" => Some(false),
        _ => None,
    }
}

pub(crate) fn encode(open: bool) -> &'static str {
    if open { "1" } else { "0" }
}

/// The remembered choice for `id`, if one was made.
pub(crate) fn load(id: &str) -> Option<bool> {
    let key = storage_key(id);
    let generation = persist::generation();
    let cached = CACHE.with(|cache| {
        let mut cache = cache.borrow_mut();
        if cache.0 != generation {
            *cache = (generation, HashMap::new());
        }
        cache.1.get(&key).copied()
    });
    if let Some(value) = cached {
        return value;
    }
    // A blocked or unreadable store reads as "no choice".
    let value = std::panic::catch_unwind(|| persist::get_string(&key))
        .ok()
        .flatten();
    let value = decode(value.as_deref());
    CACHE.with(|cache| {
        cache.borrow_mut().1.insert(key, value);
    });
    value
}

/// Records the choice for `id` and re-renders every view of it.
pub(crate) fn save(id: &str, open: bool) {
    let key = storage_key(id);
    let _ = std::panic::catch_unwind(|| persist::set_string(&key, encode(open)));
    let generation = persist::generation();
    CACHE.with(|cache| {
        let mut cache = cache.borrow_mut();
        if cache.0 != generation {
            *cache = (generation, HashMap::new());
        }
        cache.1.insert(key, Some(open));
    });
    if dioxus::core::Runtime::try_current().is_some() {
        let next = REVISION.peek().wrapping_add(1);
        *REVISION.write() = next;
    }
}

/// The remembered choice for `id`, if any. Call it while rendering: the
/// calling component re-renders when any section changes.
pub(crate) fn choice(id: &str) -> Option<bool> {
    if dioxus::core::Runtime::try_current().is_some() {
        let _ = REVISION.read();
    }
    load(id)
}

/// Whether section `id` is open: the remembered choice, else `default_open`.
/// Call it while rendering; the calling component re-renders on a change.
pub(crate) fn is_open(id: &str, default_open: bool) -> bool {
    choice(id).unwrap_or(default_open)
}

/// A `<details>` section that remembers whether it is open. `summary` is the
/// header's content; `section_id` is the section's stable id.
/// The element is controlled: the header click is handled here (the native
/// toggle is prevented) so the shown state is always the stored one.
#[component]
pub(crate) fn RememberedDetails(
    /// The section's stable id (see the module doc). `id` stays the
    /// element's own HTML id.
    section_id: String,
    #[props(default)] default_open: bool,
    #[props(default)] class: Option<String>,
    #[props(default)] style: Option<String>,
    #[props(default)] summary_class: Option<String>,
    #[props(default)] summary_style: Option<String>,
    /// Called whenever the section is shown open: on mount when it was
    /// remembered open, and each time the operator opens it (for content
    /// that loads on demand).
    #[props(default)]
    on_open: Option<EventHandler<()>>,
    #[props(extends = GlobalAttributes)] attributes: Vec<Attribute>,
    summary: Element,
    children: Element,
) -> Element {
    let open = is_open(&section_id, default_open);
    let toggle_id = section_id.clone();
    use_effect(use_reactive!(|open| {
        if open && let Some(on_open) = on_open {
            on_open.call(());
        }
    }));
    rsx! {
        details { class, style, open, "data-section-id": "{section_id}", ..attributes,
            summary { class: summary_class, style: summary_style,
                onclick: move |event: MouseEvent| {
                    event.prevent_default();
                    save(&toggle_id, !open);
                },
                {summary}
            }
            {children}
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn keys_are_stable_single_tokens() {
        assert_eq!(
            storage_key("calibration.temperature"),
            "gs26_section_open_v1.calibration.temperature"
        );
        assert_eq!(storage_key(" a.b "), storage_key("a.b"));
        assert_eq!(
            storage_key("fire_archive.fire.2026/11 #3"),
            "gs26_section_open_v1.fire_archive.fire.2026_11__3"
        );
    }

    #[test]
    fn decode_reads_only_known_values() {
        assert_eq!(decode(Some("1")), Some(true));
        assert_eq!(decode(Some("0")), Some(false));
        assert_eq!(decode(Some("true")), Some(true));
        assert_eq!(decode(Some("garbage")), None);
        assert_eq!(decode(None), None);
        for open in [true, false] {
            assert_eq!(decode(Some(encode(open))), Some(open));
        }
    }

    #[test]
    fn save_then_load_survives_a_cold_cache() {
        let id = "remembered_details_test.roundtrip";
        assert_eq!(load(id), None);
        assert!(is_open(id, true));
        save(id, false);
        assert_eq!(load(id), Some(false));
        // A relaunch: nothing in memory, the value comes from storage.
        CACHE.with(|cache| cache.borrow_mut().1.clear());
        assert_eq!(load(id), Some(false));
        assert!(!is_open(id, true));
        save(id, true);
        CACHE.with(|cache| cache.borrow_mut().1.clear());
        assert!(is_open(id, false));
    }

    #[test]
    fn a_bulk_storage_change_is_read_again() {
        let id = "remembered_details_test.generation";
        save(id, true);
        persist::remove_prefix(&storage_key(id));
        assert_eq!(
            load(id),
            None,
            "a removed value must not be served from memory"
        );
    }
}
