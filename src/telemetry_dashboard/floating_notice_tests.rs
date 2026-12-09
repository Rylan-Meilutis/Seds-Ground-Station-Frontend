use super::*;

#[test]
fn a_minimize_holds_only_for_its_problem() {
    assert!(!is_minimized(None, "lost:1"), "a notice starts expanded");
    assert!(is_minimized(Some("lost:1"), "lost:1"));
    // Reconnected, then lost again: a new episode shows expanded.
    assert!(!is_minimized(Some("lost:1"), "lost:2"));
    assert!(!is_minimized(Some("No location"), "Compass unavailable"));
}

#[test]
fn every_disconnect_after_a_connection_is_a_new_episode() {
    assert_eq!(station_episode(None, false, 0), "connecting");
    assert_eq!(station_episode(None, true, 1), "lost:1");
    assert_ne!(
        station_episode(None, true, 1),
        station_episode(None, true, 2)
    );
    assert_eq!(station_episode(Some("boom"), true, 3), "cached:boom");
}

#[test]
fn the_countdown_rounds_up_and_ends_at_zero() {
    assert_eq!(retry_in_s(Some(10_000.0), 7_200.0), Some(3));
    assert_eq!(retry_in_s(Some(10_000.0), 9_999.0), Some(1));
    assert_eq!(retry_in_s(Some(10_000.0), 10_000.0), None);
    assert_eq!(retry_in_s(None, 0.0), None);
    assert_eq!(retry_in_s(Some(f64::NAN), 0.0), None);
}

#[test]
fn the_chip_says_the_state_and_the_countdown() {
    assert_eq!(
        station_chip_label(false, true, Some(4)),
        "Disconnected · retry 4 s"
    );
    assert_eq!(
        station_chip_label(false, true, None),
        "Disconnected · retrying"
    );
    assert_eq!(station_chip_label(false, false, Some(4)), "Connecting…");
    assert_eq!(station_chip_label(true, true, None), "Saved dashboard");
}

fn colors() -> NoticeColors {
    NoticeColors {
        border: "#f00".into(),
        background: "#300".into(),
        text: "#fee".into(),
    }
}

#[test]
fn expanded_it_has_its_title_body_and_a_minimize_button() {
    let mut dom = VirtualDom::new(|| {
        rsx! {
            FloatingStack {
                FloatingNotice { kind: "station", class: "gs26-connection-notice", title: "Station connection", chip: "Disconnected · retry 3 s", icon: ChipIcon::Station, episode: "lost:1", colors: colors(),
                    p { "Station disconnected." }
                    button { "Reconnect now" }
                }
            }
        }
    });
    dom.rebuild_in_place();
    let html = dioxus::ssr::render(&dom);
    assert!(html.contains("class=\"gs26-floating-stack\""), "{html}");
    assert!(html.contains("data-floating-state=\"expanded\""), "{html}");
    assert!(html.contains("role=\"alert\""), "{html}");
    assert!(
        html.contains("aria-label=\"Minimize Station connection\""),
        "{html}"
    );
    assert!(html.contains("Reconnect now"), "{html}");
    assert!(
        !html.contains("data-floating-state=\"minimized\""),
        "{html}"
    );
}

#[test]
fn a_warn_only_notice_is_a_status_not_an_alert() {
    let mut dom = VirtualDom::new(|| {
        rsx! {
            FloatingNotice { kind: "location", title: "Your location", chip: "No location", icon: ChipIcon::Location, episode: "x", colors: colors(), role: "status",
                p { "User location unavailable." }
            }
        }
    });
    dom.rebuild_in_place();
    let html = dioxus::ssr::render(&dom);
    assert!(html.contains("role=\"status\""), "{html}");
    assert!(!html.contains("role=\"alert\""), "{html}");
    assert!(html.contains("data-floating-notice=\"location\""), "{html}");
}

#[test]
fn the_location_notice_follows_the_map_overlay() {
    let mut dom = VirtualDom::new(|| {
        rsx! { LocationNotice { colors: colors() } }
    });
    dom.rebuild_in_place();
    assert_eq!(dioxus::ssr::render(&dom), "", "no warning, no notice");

    let mut dom = VirtualDom::new(|| {
        use_hook(|| {
            *MAP_OVERLAY.write() = MapOverlay {
                mounted: true,
                fullscreen: false,
                warning: Some("User location unavailable.".into()),
                warning_chip: "No location",
            }
        });
        rsx! { LocationNotice { colors: colors() } }
    });
    dom.rebuild_in_place();
    let html = dioxus::ssr::render(&dom);
    assert!(html.contains("User location unavailable."), "{html}");
    assert!(html.contains("data-floating-notice=\"location\""), "{html}");
}
