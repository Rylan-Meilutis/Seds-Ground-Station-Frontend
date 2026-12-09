//! The 2D map runtime (MapLibre), injected into the page as one inline
//! classic script. `static/ground_map/` keeps it in parts that only make
//! sense joined: they share top-level state and call each other, so they are
//! concatenated here in file-name order (tests/test_ground_map_parts.py
//! keeps this list in step with the directory).
pub(crate) const GROUND_MAP_JS: &str = concat!(
    include_str!("../static/ground_map/00_state_and_runtime.js"),
    include_str!("../static/ground_map/01_tile_cache.js"),
    include_str!("../static/ground_map/02_tile_protocol.js"),
    include_str!("../static/ground_map/03_geometry_and_markers.js"),
    include_str!("../static/ground_map/04_tile_ranges_and_zoom.js"),
    include_str!("../static/ground_map/05_prefetch.js"),
    include_str!("../static/ground_map/06_controls_and_sources.js"),
    include_str!("../static/ground_map/07_follow_camera.js"),
    include_str!("../static/ground_map/08_heading_and_gestures.js"),
    include_str!("../static/ground_map/09_style_and_raster_fallback.js"),
    include_str!("../static/ground_map/10_map_hooks.js"),
    include_str!("../static/ground_map/11_init_and_markers.js"),
    include_str!("../static/ground_map/12_overlays.js"),
    include_str!("../static/ground_map/13_layers.js"),
    include_str!("../static/ground_map/14_api.js"),
    include_str!("../static/ground_map/15_user_motion.js"),
    include_str!("../static/ground_map/16_plain_base.js"),
    include_str!("../static/ground_map/17_replay_cursor.js"),
    include_str!("../static/ground_map/18_cached_tiles.js"),
);
