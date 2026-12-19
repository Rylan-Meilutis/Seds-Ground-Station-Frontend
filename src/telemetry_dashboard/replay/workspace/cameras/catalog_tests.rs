use super::*;
use crate::telemetry_dashboard::local_station::media;
use std::sync::Arc;

fn local(stream: &str, file: &str, start: i64, end: i64, timing: &str) -> media::Clip {
    media::Clip {
        kind: Kind::Video,
        stream: stream.into(),
        file: file.into(),
        path: format!("media/video/{stream}/{file}"),
        start_ms: start,
        end_ms: end,
        media_type: "video/mp4".into(),
        timing: timing.into(),
        body: Arc::new(vec![0, 1, 2]),
    }
}

const RECORDED: &str = "name_local_time_and_last_write";

#[test]
fn a_retired_recording_reports_access_loss_without_an_http_error() {
    use dioxus::prelude::*;
    use std::cell::Cell;

    crate::auth::hold_station_identity_for_test();
    let mut dom = VirtualDom::new(|| rsx! { div {} });
    dom.rebuild_in_place();
    dom.in_scope(ScopeId::ROOT, || {
        let active = Rc::new(Cell::new(true));
        let selected = active.clone();
        let owner = ExportOwner::capture_selected(move || selected.get()).unwrap();
        let source = SegmentSource::station(owner);
        let catalog = CameraIndex::make(0, 100, [], Some(source));
        active.set(false);
        assert!(catalog.choices().is_empty());
        assert_eq!(
            catalog.unavailable_reason().as_deref(),
            Some("Access to saved cameras changed.")
        );
    });
}

#[test]
fn menu_ranges_join_adjacent_clips_and_exclude_gaps_overlaps_and_outside_times() {
    use dioxus::prelude::*;
    let mut dom = VirtualDom::new(|| rsx! { div {} });
    dom.rebuild_in_place();
    dom.in_scope(ScopeId::ROOT, || {
        let media = Media {
            clips: vec![
                local("desk", "first.mp4", 10, 100, RECORDED),
                local("desk", "next.mp4", 100, 200, RECORDED),
                local("desk", "overlap.mp4", 180, 220, RECORDED),
                local("desk", "last.mp4", 300, 400, RECORDED),
                local("mix", "studio.mp4", 40, 60, RECORDED),
            ],
            video: serde_json::json!({"recorded_program_files":[{"stream":"mix","file":"studio.mp4"}]}),
            ..Default::default()
        };
        let catalog = file_cameras("notebook", 50, 300, Some(&media));
        assert_eq!(catalog.ranges(), BTreeMap::from([
            ("camera:desk".into(), format!("{} – {}, {} – {}, {}",
                clock_label(50), clock_label(179), clock_label(200), clock_label(219), clock_label(300))),
            ("program:mix".into(), format!("{} – {}", clock_label(50), clock_label(59))),
        ]));
    });
}

#[test]
fn menu_ranges_keep_fully_ambiguous_choices_and_withhold_unavailable_catalogs() {
    let media = Media {
        clips: vec![
            local("desk", "first.mp4", 10, 100, RECORDED),
            local("desk", "second.mp4", 10, 100, RECORDED),
        ],
        ..Default::default()
    };
    let catalog = file_cameras("notebook", 10, 100, Some(&media));
    assert_eq!(
        catalog.ranges(),
        BTreeMap::from([(
            catalog.choices()[0].0.clone(),
            "No unambiguous video interval".into()
        )])
    );
    assert!(
        CameraCatalog::Unavailable("Access changed".into())
            .ranges()
            .is_empty()
    );
}

#[test]
fn camera_overlap_stays_blank_and_preserves_original_media_offset_on_resume() {
    let media = Media {
        clips: vec![
            local("desk", "first.mp4", 100, 600, RECORDED),
            local("desk", "second.mp4", 500, 700, RECORDED),
            local("desk", "third.mp4", 800, 1000, RECORDED),
        ],
        ..Default::default()
    };
    let catalog = file_cameras("notebook", 200, 900, Some(&media));
    let CameraCatalog::Ready(index) = catalog else {
        panic!("Expected the selected file")
    };
    let track = &index.tracks["camera:desk"];
    let Coverage::Playing(clip, SegmentSource::File(bytes)) = track.coverage(200) else {
        panic!("Start of the capture")
    };
    assert_eq!(clip.start_ms, 100);
    assert!(Arc::ptr_eq(bytes, &media.clips[0].body));
    assert!(matches!(track.coverage(500), Coverage::Ambiguous));
    assert_eq!(track.next_available(500, index.end_ms), Some(600));
    let Coverage::Playing(clip, _) = track.coverage(600) else {
        panic!("Overlap ended")
    };
    assert_eq!(clip.start_ms, 500);
    assert!(matches!(track.coverage(700), Coverage::Gap));
    assert_eq!(track.next_available(700, index.end_ms), Some(800));
    assert_eq!(track.next_available(700, 750), None);
}

#[test]
fn file_track_roles_come_from_the_recorded_program_association_only() {
    let mut media = Media {
        clips: vec![
            local("program", "camera.mp4", 100, 300, RECORDED),
            local("desk", "mix.mp4", 100, 300, RECORDED),
            local("notebook", "old.mp4", 100, 300, "name_as_utc"),
            local("unknown", "unknown.mp4", 100, 300, ""),
            local("other", "outside.mp4", 301, 600, RECORDED),
        ],
        ..Default::default()
    };
    let catalog = file_cameras("notebook", 100, 300, Some(&media));
    assert_eq!(
        catalog
            .choices()
            .into_iter()
            .map(|(key, _)| key)
            .collect::<Vec<_>>(),
        ["camera:desk", "camera:program"]
    );
    media.video =
        serde_json::json!({"recorded_program_files":[{"stream":"desk","file":"mix.mp4"}]});
    let catalog = file_cameras("notebook", 100, 300, Some(&media));
    assert_eq!(
        catalog.choices(),
        vec![
            ("camera:program".into(), "program".into()),
            ("program:desk".into(), "Main stream · desk".into())
        ]
    );
}

#[test]
fn malformed_or_misplaced_file_media_cannot_become_a_camera() {
    let mut outside = local("desk", "demo.mp4", 100, 300, RECORDED);
    outside.path = "other/demo.mp4".into();
    let mut unsupported = local("desk", "other.mp4", 100, 300, RECORDED);
    unsupported.media_type = "audio/wav".into();
    let media = Media {
        clips: vec![
            outside,
            unsupported,
            local("desk", "../other.mp4", 100, 300, RECORDED),
        ],
        ..Default::default()
    };
    assert!(
        file_cameras("notebook", 100, 300, Some(&media))
            .choices()
            .is_empty()
    );
    assert!(matches!(
        file_cameras("notebook", 100, 300, None),
        CameraCatalog::Unavailable(_)
    ));
}

#[test]
fn file_index_preserves_the_exporters_timing_provenance() {
    let mut files = BTreeMap::from([
        ("media/index.json".into(), serde_json::to_vec(&serde_json::json!({"clips":[{
            "kind":"video","stream":"desk","file":"sample.mp4","path":"media/video/desk/sample.mp4",
            "start_ms":100,"end_ms":300,"timing":RECORDED,"media_type":"video/mp4","bytes":3
        }]})).unwrap()),
        ("media/video/desk/sample.mp4".into(), vec![0,1,2])
    ]);
    let media = media::take(&mut files).expect("Synthetic file index");
    assert_eq!(media.clips[0].timing, RECORDED);
    assert_eq!(
        file_cameras("notebook", 100, 300, Some(&media))
            .choices()
            .len(),
        1
    );
}
