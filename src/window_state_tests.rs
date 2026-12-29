use super::*;

/// 1920x1080 primary at the origin, scale 1.
const PRIMARY: Monitor = Monitor {
    x: 0,
    y: 0,
    width: 1920,
    height: 1080,
    scale: 1.0,
};
/// A 4K monitor at 200 % to the right of the primary (physical pixels).
const RIGHT_HIDPI: Monitor = Monitor {
    x: 1920,
    y: 0,
    width: 3840,
    height: 2160,
    scale: 2.0,
};

fn stored(saved: SavedWindow) -> String {
    serde_json::to_string(&saved).unwrap()
}

fn normal_at(x: i32, y: i32, width: f64, height: f64) -> SavedWindow {
    SavedWindow {
        maximized: false,
        position: Some((x, y)),
        width,
        height,
    }
}

fn assert_default_maximized(launch: Launch, monitor: Monitor) {
    assert_eq!(launch.mode, LaunchMode::Maximized);
    assert_eq!(launch.restore, default_restore(Some(monitor)));
    let (x, y) = launch
        .restore
        .position
        .expect("placed on the primary monitor");
    assert!(monitor.contains(f64::from(x), f64::from(y)));
}

#[test]
fn no_saved_state_opens_maximized_on_the_primary_monitor() {
    let launch = decide(None, false, &[RIGHT_HIDPI, PRIMARY], Some(PRIMARY));
    assert_default_maximized(launch, PRIMARY);
    assert_eq!(launch.restore.width, 1280.0);
    assert_eq!(launch.restore.height, 800.0);
    assert_eq!(launch.restore.position, Some((320, 140)));
}

#[test]
fn saved_maximized_opens_maximized_and_keeps_its_restore_size() {
    let saved = SavedWindow {
        maximized: true,
        ..normal_at(100, 80, 1000.0, 700.0)
    };
    let launch = decide(Some(&stored(saved)), false, &[PRIMARY], Some(PRIMARY));
    assert_eq!(launch.mode, LaunchMode::Maximized);
    assert_eq!(
        launch.restore,
        RestoreRect {
            position: Some((100, 80)),
            width: 1000.0,
            height: 700.0
        }
    );
}

#[test]
fn saved_normal_on_screen_reopens_at_that_rect() {
    let saved = normal_at(200, 150, 1100.0, 750.0);
    let launch = decide(Some(&stored(saved)), false, &[PRIMARY], Some(PRIMARY));
    assert_eq!(launch.mode, LaunchMode::Normal);
    assert_eq!(launch.restore.position, Some((200, 150)));
    assert_eq!(
        (launch.restore.width, launch.restore.height),
        (1100.0, 750.0)
    );
}

#[test]
fn saved_normal_on_a_second_hidpi_monitor_is_kept() {
    // 1600x1000 logical is 3200x2000 physical: fits the 4K monitor at 200 %.
    let saved = normal_at(2100, 60, 1600.0, 1000.0);
    let launch = decide(
        Some(&stored(saved)),
        false,
        &[PRIMARY, RIGHT_HIDPI],
        Some(PRIMARY),
    );
    assert_eq!(launch.mode, LaunchMode::Normal);
    assert_eq!(launch.restore.position, Some((2100, 60)));
}

#[test]
fn saved_position_off_every_monitor_opens_maximized_on_the_primary() {
    // The second monitor was unplugged.
    let saved = normal_at(2100, 60, 1200.0, 800.0);
    let launch = decide(Some(&stored(saved)), false, &[PRIMARY], Some(PRIMARY));
    assert_default_maximized(launch, PRIMARY);
    // Above the top edge: the title bar cannot be reached.
    let saved = normal_at(100, -500, 800.0, 600.0);
    let launch = decide(Some(&stored(saved)), false, &[PRIMARY], Some(PRIMARY));
    assert_default_maximized(launch, PRIMARY);
}

#[test]
fn saved_size_larger_than_its_monitor_opens_maximized() {
    let saved = normal_at(0, 0, 2500.0, 900.0);
    let launch = decide(Some(&stored(saved)), false, &[PRIMARY], Some(PRIMARY));
    assert_default_maximized(launch, PRIMARY);
    // Fits in physical pixels but not in logical ones at 200 %.
    let saved = normal_at(1950, 10, 2000.0, 1200.0);
    let launch = decide(
        Some(&stored(saved)),
        false,
        &[PRIMARY, RIGHT_HIDPI],
        Some(PRIMARY),
    );
    assert_default_maximized(launch, PRIMARY);
}

#[test]
fn corrupt_or_implausible_entry_opens_maximized() {
    for entry in [
        "",
        "not json",
        "{\"maximized\":false}",
        "{\"maximized\":false,\"width\":-5,\"height\":600}",
        "{\"maximized\":false,\"width\":0,\"height\":600}",
        "{\"maximized\":false,\"width\":1e300,\"height\":600}",
        "[1,2,3]",
    ] {
        let launch = decide(Some(entry), false, &[PRIMARY], Some(PRIMARY));
        assert_default_maximized(launch, PRIMARY);
    }
}

#[test]
fn fullscreen_request_wins_over_everything() {
    let normal = stored(normal_at(200, 150, 1100.0, 750.0));
    let maximized = stored(SavedWindow {
        maximized: true,
        ..normal_at(200, 150, 1100.0, 750.0)
    });
    for entry in [
        None,
        Some(normal.as_str()),
        Some(maximized.as_str()),
        Some("junk"),
    ] {
        let launch = decide(entry, true, &[PRIMARY], Some(PRIMARY));
        assert_eq!(launch.mode, LaunchMode::Fullscreen, "{entry:?}");
    }
    let off_screen = stored(normal_at(9000, 9000, 800.0, 600.0));
    let launch = decide(Some(&off_screen), true, &[PRIMARY], Some(PRIMARY));
    assert_eq!(launch.mode, LaunchMode::Fullscreen);
    assert_eq!(launch.restore, default_restore(Some(PRIMARY)));
}

#[test]
fn tiny_saved_size_is_clamped_to_the_minimum() {
    let saved = normal_at(100, 100, 50.0, 20.0);
    let launch = decide(Some(&stored(saved)), false, &[PRIMARY], Some(PRIMARY));
    assert_eq!(launch.mode, LaunchMode::Normal);
    assert_eq!(
        (launch.restore.width, launch.restore.height),
        (MIN_WIDTH, MIN_HEIGHT)
    );
}

#[test]
fn saved_without_position_is_checked_against_the_primary() {
    // Wayland reports no window position.
    let saved = SavedWindow {
        position: None,
        ..normal_at(0, 0, 1000.0, 700.0)
    };
    let launch = decide(Some(&stored(saved)), false, &[PRIMARY], Some(PRIMARY));
    assert_eq!(launch.mode, LaunchMode::Normal);
    assert_eq!(launch.restore.position, None);
    let saved = SavedWindow {
        position: None,
        ..normal_at(0, 0, 3000.0, 700.0)
    };
    let launch = decide(Some(&stored(saved)), false, &[PRIMARY], Some(PRIMARY));
    assert_default_maximized(launch, PRIMARY);
}

#[test]
fn unknown_monitors_trust_the_saved_rect() {
    let saved = normal_at(5000, 5000, 1000.0, 700.0);
    let launch = decide(Some(&stored(saved)), false, &[], None);
    assert_eq!(launch.mode, LaunchMode::Normal);
    assert_eq!(launch.restore.position, Some((5000, 5000)));
    let launch = decide(None, false, &[], None);
    assert_eq!(launch.mode, LaunchMode::Maximized);
    assert_eq!(launch.restore.position, None);
}

#[test]
fn primary_missing_falls_back_to_the_first_monitor() {
    let launch = decide(None, false, &[RIGHT_HIDPI], None);
    assert_default_maximized(launch, RIGHT_HIDPI);
    // 1280x800 logical centred on 3840x2160 physical at 200 %.
    assert_eq!(launch.restore.position, Some((1920 + 640, 280)));
}

#[test]
fn default_size_fits_a_small_monitor() {
    let small = Monitor {
        x: 0,
        y: 0,
        width: 1024,
        height: 600,
        scale: 1.0,
    };
    let restore = default_restore(Some(small));
    assert!(restore.width <= 1024.0 && restore.height <= 600.0);
    assert!(restore.width >= MIN_WIDTH && restore.height >= MIN_HEIGHT);
}

#[test]
fn stored_entry_round_trips_and_launch_seeds_it() {
    let saved = normal_at(10, 20, 900.0, 600.0);
    assert_eq!(parse(&stored(saved)), Some(saved));
    let launch = decide(None, false, &[PRIMARY], Some(PRIMARY));
    let seeded = launch.as_saved();
    assert!(seeded.maximized);
    assert_eq!(seeded.width, launch.restore.width);
    let launch = decide(None, true, &[PRIMARY], Some(PRIMARY));
    assert!(
        launch.as_saved().maximized,
        "fullscreen is not a normal rect"
    );
}
