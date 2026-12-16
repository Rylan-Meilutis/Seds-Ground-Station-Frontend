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
    assert_eq!(elapsed_label(7), "0:00.007");
    assert_eq!(Interval::new(1000, 2000).unwrap().fraction(1250), 0.25);
}
