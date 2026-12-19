use super::*;

#[test]
fn a_stretched_drawing_puts_the_visible_part_across_the_plot() {
    let plot = PlotBox::new(6.0, 0.0, 100.0, 50.0);
    assert_eq!(stretch((0.0, 1.0), plot), "matrix(1 0 0 1 0 0)");
    // The middle half: x 31 (plot fraction 0.25) lands on the left edge, x 81 on the right.
    let transform = stretch((0.25, 0.75), plot);
    assert_eq!(transform, "matrix(2 0 0 1 -56 0)");
    let at = |x: f64| 2.0 * x - 56.0;
    assert_eq!((at(31.0), at(81.0)), (6.0, 106.0));
}

#[test]
fn the_default_view_draws_the_whole_range() {
    assert_eq!(visible_range(None, (0.0, 12.5)), (0.0, 12.5));
}

#[test]
fn a_zoomed_view_draws_only_its_part() {
    assert_eq!(visible_range(Some((2.0, 4.0)), (0.0, 12.5)), (2.0, 4.0));
    // Reversed ends read the same.
    assert_eq!(visible_range(Some((4.0, 2.0)), (0.0, 12.5)), (2.0, 4.0));
}

#[test]
fn a_linked_view_is_cut_to_this_graphs_range() {
    // A linked graph with a longer time axis zoomed to 8..20 s; this one ends at 12.5 s.
    assert_eq!(visible_range(Some((8.0, 20.0)), (0.0, 12.5)), (8.0, 12.5));
    assert_eq!(visible_range(Some((-3.0, 1.0)), (0.0, 12.5)), (0.0, 1.0));
}

#[test]
fn a_view_that_misses_the_range_or_is_no_range_shows_the_default() {
    assert_eq!(visible_range(Some((20.0, 30.0)), (0.0, 12.5)), (0.0, 12.5));
    assert_eq!(
        visible_range(Some((f64::NAN, 3.0)), (0.0, 12.5)),
        (0.0, 12.5)
    );
    assert_eq!(visible_range(Some((3.0, 3.0)), (0.0, 12.5)), (0.0, 12.5));
    assert_eq!(visible_range(Some((1.0, 2.0)), (5.0, 5.0)), (5.0, 5.0));
}

#[test]
fn the_deepest_zoom_is_kept_but_a_sliver_is_not() {
    let span = 1000.0;
    let deepest = span * MIN_FRACTION;
    assert_eq!(
        visible_range(Some((100.0, 100.0 + deepest)), (0.0, span)),
        (100.0, 100.0 + deepest)
    );
    assert_eq!(
        visible_range(Some((100.0, 100.0 + deepest * 0.1)), (0.0, span)),
        (0.0, span)
    );
}

#[test]
fn the_script_and_rust_share_the_deepest_zoom() {
    assert!(SCRIPT.contains("const MIN_FRACTION = 1 / 500;"));
    assert_eq!(MIN_FRACTION, 1.0 / 500.0);
}

#[test]
fn the_reset_button_is_a_short_ghost_button_named_for_its_graph() {
    let source = include_str!("graph_zoom.rs");
    assert!(source.contains(r#"class: "gs-btn gs-btn--ghost gs26-zoom-reset""#));
    assert!(source.contains(r#"aria_label: "Reset zoom on {label}", "Reset zoom""#));
    let css = include_str!("controls.css");
    let rule = css
        .lines()
        .find(|line| line.starts_with(".gs26-zoom-reset "))
        .expect("the reset button's rule");
    // Upper-right corner, never full width.
    assert!(rule.contains("top:") && rule.contains("right:"), "{rule}");
    assert!(rule.contains("width:auto"), "{rule}");
}

#[test]
fn axis_labels_keep_the_graphs_text_until_zoomed() {
    let whole = (0.0, 12.0);
    let default = |v: f64| format!("{v:.0}");
    assert_eq!(x_label_text(12.0, whole, whole, default), "12");
    // Zoomed to 2.31..2.33 s: enough digits to tell the ends apart.
    let near = (2.31, 2.33);
    assert_eq!(x_label_text(2.31, near, whole, default), "2.310");
    assert_eq!(x_label_text(2.33, near, whole, default), "2.330");
    assert_eq!(x_label_text(3.0, (0.0, 6.0), whole, default), "3.0");
    assert_eq!(x_label_text(-0.0001, (-1.0, 1.0), whole, default), "0.0");
}
