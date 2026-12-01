use super::*;

#[test]
fn backoff_doubles_from_base_and_stops_at_the_cap() {
    let mut backoff = ReconnectBackoff::new(250);
    // unit 1.0 = the top of each jittered range = the ceiling itself.
    let ceilings: Vec<u64> = (0..9).map(|_| backoff.next_delay_ms(10_000, 1.0)).collect();
    assert_eq!(
        ceilings,
        [250, 500, 1_000, 2_000, 4_000, 8_000, 10_000, 10_000, 10_000]
    );
    assert_eq!(backoff.failures(), 9);
    // Huge failure counts neither overflow nor exceed the cap.
    for _ in 0..200 {
        assert!(backoff.next_delay_ms(10_000, 1.0) <= 10_000);
    }
}

#[test]
fn jitter_keeps_each_delay_between_half_and_all_of_its_step() {
    for failures in 0..12u32 {
        for unit in [0.0, 0.1, 0.5, 0.9, 0.999_999, 1.0] {
            let mut backoff = ReconnectBackoff::new(250);
            for _ in 0..failures {
                backoff.next_delay_ms(10_000, 0.5);
            }
            let ceiling = backoff.ceiling_ms(10_000);
            let delay = backoff.next_delay_ms(10_000, unit);
            assert!(
                delay >= ceiling / 2 && delay <= ceiling,
                "failures={failures} unit={unit} delay={delay} ceiling={ceiling}"
            );
        }
    }
    // Different draws spread clients; out-of-range draws are clamped.
    let mut low = ReconnectBackoff::new(1_000);
    let mut high = ReconnectBackoff::new(1_000);
    assert_eq!(low.next_delay_ms(30_000, 0.0), 500);
    assert_eq!(high.next_delay_ms(30_000, 1.0), 1_000);
    assert_eq!(
        ReconnectBackoff::new(1_000).next_delay_ms(30_000, f64::NAN),
        500
    );
    assert_eq!(
        ReconnectBackoff::new(1_000).next_delay_ms(30_000, 7.0),
        1_000
    );
    assert_eq!(
        ReconnectBackoff::new(1_000).next_delay_ms(30_000, -3.0),
        500
    );
}

#[test]
fn jitter_draws_are_uniform_units() {
    let draws: Vec<f64> = (0..256).map(|_| jitter_unit()).collect();
    assert!(draws.iter().all(|d| (0.0..1.0).contains(d)));
    let distinct: std::collections::HashSet<u64> = draws.iter().map(|d| d.to_bits()).collect();
    assert!(distinct.len() > 200, "OS random source must vary");
}

#[test]
fn backoff_resets_to_the_base_after_a_success() {
    let mut backoff = ReconnectBackoff::new(250);
    for _ in 0..6 {
        backoff.next_delay_ms(10_000, 1.0);
    }
    assert_eq!(backoff.ceiling_ms(10_000), 10_000);
    backoff.reset();
    assert_eq!(backoff.failures(), 0);
    assert_eq!(backoff.next_delay_ms(10_000, 1.0), 250);
    assert_eq!(backoff.next_delay_ms(10_000, 1.0), 500);
}

#[test]
fn the_logged_outage_no_longer_hammers_the_station() {
    // 285 "Network is unreachable" failures in a row: the old supervisor
    // waited a fixed 250 ms (285 attempts in ~71 s plus connect time). With
    // the backoff the same 285 failures need at least ~23 minutes, so the
    // same outage produces far fewer attempts.
    let mut backoff = ReconnectBackoff::new(250);
    let total_min: u64 = (0..285).map(|_| backoff.next_delay_ms(10_000, 0.0)).sum();
    assert!(total_min >= 285 * 4_000, "{total_min}");
}

#[test]
fn identical_lines_inside_the_window_collapse_to_one_summary() {
    let mut log = RepeatCollapser::new(60_000);
    let line =
        "[WS] connect error: [WS] connect failed: IO error: Network is unreachable (os error 51)";
    assert_eq!(log.record(line, 0), vec![line.to_owned()]);
    for i in 1..=284 {
        assert!(
            log.record(line, i * 200).is_empty(),
            "repeat {i} is suppressed"
        );
    }
    let summary = log.flush().expect("suppressed repeats are reported");
    assert_eq!(summary, format!("{line} … repeated 284 times in 57 s"));
    assert_eq!(log.flush(), None, "flush reports once");
}

#[test]
fn a_different_line_or_an_expired_window_writes_the_summary_first() {
    let mut log = RepeatCollapser::new(60_000);
    let a = "[WS] connect error: unreachable";
    let b = "[WS] connect error: [WS] connect timed out after 8s";
    log.record(a, 0);
    log.record(a, 1_000);
    log.record(a, 2_000);
    assert_eq!(
        log.record(b, 3_000),
        vec![format!("{a} … repeated 2 times in 2 s"), b.to_owned()]
    );
    // A line seen once has nothing to summarise.
    assert_eq!(log.record(a, 4_000), vec![a.to_owned()]);
    log.record(a, 30_000);
    // Same line after the 60 s window: summary of the old window, then the
    // line again to open a new window.
    assert_eq!(
        log.record(a, 64_000),
        vec![format!("{a} … repeated 1 times in 26 s"), a.to_owned()]
    );
    assert!(log.record(a, 65_000).is_empty());
}

#[test]
fn unreachable_errors_are_network_down_on_every_platform() {
    for text in [
        "[WS] connect failed: IO error: Network is unreachable (os error 51)",
        "request send failed: reqwest::Error { kind: Request, source: hyper_util::client::legacy::Error(Connect, ConnectError(\"tcp connect error\", 192.168.3.7:443, Os { code: 51, kind: NetworkUnreachable, message: \"Network is unreachable\" })) }",
        "IO error: No route to host (os error 65)",
        "IO error: connect (os error 113)",
        "IO error: (os error 101)",
        "IO error: (os error 10051)",
        "Os { code: 65, kind: HostUnreachable, message: \"No route to host\" }",
    ] {
        assert_eq!(
            classify_link_error(text),
            LinkFailure::NetworkDown,
            "{text}"
        );
    }
    // Not to be confused with other codes that merely contain the digits.
    assert_ne!(
        classify_link_error("IO error: (os error 510)"),
        LinkFailure::NetworkDown
    );
}

#[test]
fn timeouts_drops_and_other_errors_are_told_apart() {
    assert_eq!(
        classify_link_error("[WS] connect timed out after 8s"),
        LinkFailure::TimedOut
    );
    assert_eq!(
        classify_link_error("reqwest::Error { kind: Request, source: TimedOut }"),
        LinkFailure::TimedOut
    );
    assert_eq!(
        classify_link_error(
            "IO error: peer closed connection without sending TLS close_notify: https://docs.rs/rustls"
        ),
        LinkFailure::Dropped
    );
    assert_eq!(
        classify_link_error("Connection reset by peer (os error 54)"),
        LinkFailure::Dropped
    );
    assert_eq!(
        classify_link_error("websocket closed"),
        LinkFailure::Dropped
    );
    assert_eq!(
        classify_link_error("HTTP 403: forbidden"),
        LinkFailure::Other
    );
}

#[test]
fn an_os_network_change_wakes_a_reconnect_wait_immediately() {
    let runtime = tokio::runtime::Builder::new_current_thread()
        .enable_time()
        .build()
        .unwrap();
    runtime.block_on(async {
        let seen = network_generation();
        let started = std::time::Instant::now();
        let notifier = std::thread::spawn(|| {
            std::thread::sleep(std::time::Duration::from_millis(50));
            // Off-thread like the Apple dispatch queue / Android callback.
            note_network_path(true);
        });
        let woke = sleep_or_network_change(30_000, seen).await;
        notifier.join().unwrap();
        assert!(woke, "woken by the network change, not the timer");
        assert!(started.elapsed() < std::time::Duration::from_secs(5));
        assert!(!os_reports_network_down());

        // A change that happened before the wait began is not missed.
        let stale = network_generation();
        note_network_path(false);
        assert!(os_reports_network_down());
        assert!(sleep_or_network_change(30_000, stale).await);

        // Without a change the timer decides.
        let seen = network_generation();
        assert!(!sleep_or_network_change(20, seen).await);
        note_network_path(true);
    });
}
