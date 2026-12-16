use super::*;

fn note(id: &str, timestamp_ms: i64) -> Event {
    Event {
        id: id.into(),
        timestamp_ms,
        label: "Notebook entry".into(),
        ..Event::default()
    }
}

#[test]
fn timeline_orders_observed_events_and_keeps_coincident_labels_and_provenance() {
    let literal = "Shelf  A <left> / Right";
    let mut first = note("first", 103);
    first.label = literal.into();
    let input = vec![
        note("end", 105),
        first,
        note("also", 103),
        note("start", 100),
        note("outside", 106),
    ];
    let listed = listed_events(input, 100, 105);
    let ids: Vec<_> = listed.iter().map(|row| row.id.as_str()).collect();
    assert_eq!(ids, ["start", "first", "also", "end"]);
    assert_eq!(listed[1].label, literal);
    let supplied: Event = serde_json::from_str(
        r#"{"id":"a","timestamp_ms":0,"kind":"note","label":"Book","provenance":"Notebook"}"#,
    )
    .unwrap();
    assert_eq!(supplied.source, "Notebook");
    assert!(serde_json::from_str::<Event>(r#"{"id":"a","label":"No time"}"#).is_err());
}

#[test]
fn timeline_keyboard_seeks_stay_within_the_observed_interval() {
    let bounds = Interval::new(403, 2044).unwrap();
    assert_eq!(bounds.keyboard(&Key::End, 600), Some(2044));
    assert_eq!(bounds.keyboard(&Key::Home, 1900), Some(403));
    assert_eq!(bounds.keyboard(&Key::ArrowLeft, 1200), Some(403));
    assert_eq!(bounds.keyboard(&Key::ArrowRight, 500), Some(1500));
    assert_eq!(bounds.keyboard(&Key::ArrowRight, 1900), Some(2044));
    assert_eq!(bounds.keyboard(&Key::Tab, 1500), None);
    assert_eq!(Interval::new(2, 1), None);
    let instant = Interval::new(0, 0).unwrap();
    assert_eq!(instant.fraction(0), 0.0);
    assert_eq!(listed_events(vec![note("only", 0)], 0, 0).len(), 1);
}

#[test]
fn timeline_shows_recorded_milliseconds_and_elapsed_across_midnight() {
    assert_eq!(with_millis("11:59:59 PM", -1), "11:59:59.999 PM");
    assert_eq!(with_millis("00:00:00", 0), "00:00:00.000");
    assert_eq!(with_millis("--:--:--", i64::MAX), "--:--:--");
    assert_eq!(elapsed_label(3_601_002), "1:00:01.002");
    assert_eq!(elapsed_label(7), "0.007 s");
    assert_eq!(elapsed_label(250), "0.25 s");
    assert_eq!(elapsed_label(12_000), "12 s");
    assert_eq!(elapsed_label(30_000), "30 s");
    assert_eq!(elapsed_label(65_000), "1:05");
    assert_eq!(Interval::new(1000, 2000).unwrap().fraction(1250), 0.25);
}

#[test]
fn the_scrubber_sits_between_its_event_marks_and_time_ticks_with_elapsed_of_duration() {
    fn app() -> Element {
        rsx! {
            Timeline {
                start_ms:1000, end_ms:31000, at_ms:13000, playing:false, speed:1.0,
                events:vec![note("entry", 8000)],
                on_seek:|_| {}, on_play:|_| {}, on_speed:|_| {}
            }
        }
    }
    let mut dom = VirtualDom::new(app);
    dom.rebuild_in_place();
    let html = dioxus::ssr::render(&dom);
    let timeline = html.split("data-r1-timeline=").nth(1).unwrap();
    let event = timeline.find("data-r1-marker-ms=").unwrap();
    let slider = timeline.find("data-r1-scrubber=").unwrap();
    let ticks = timeline.find("data-r1-ticks=").unwrap();
    assert!(event < slider && slider < ticks);
    assert!(timeline.contains("12 s of 30 s"));
    assert!(!timeline.contains("class=\"gs26-r1-buttons\""));
    assert!(!timeline.contains("class=\"gs26-r1-transport\""));
}
