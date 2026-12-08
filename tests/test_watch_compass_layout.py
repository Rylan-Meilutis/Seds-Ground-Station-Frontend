"""The watch compass pages place their text with the shared layout.

The geometry itself is unit-tested in both watch cores against the
`compass_layout` vectors (CompassLayoutTests.swift, CompassLayoutVectorsTest.kt);
these checks pin that the pages use it, so no text is stacked freely over
the map buttons again (docs/watch-companion.md "Compass").
"""

import json
import unittest
from pathlib import Path

ROOT = Path(__file__).resolve().parents[1]
APPLE = ROOT / "watch/apple"
WEAR = ROOT / "watch/wear"


def read(path: Path) -> str:
    return path.read_text(encoding="utf-8")


class CompassLayoutUse(unittest.TestCase):
    def test_vectors_cover_the_apple_and_wear_sizes(self):
        block = json.loads(read(ROOT / "watch/test-vectors.json"))["compass_layout"]
        names = {s["name"] for s in block["screens"]}
        for name in ["apple_41mm", "apple_45mm", "apple_46mm", "wear_192dp", "wear_213dp", "wear_227dp"]:
            self.assertIn(name, names)
        self.assertEqual(block["lines"], ["banner", "title", "subtitle", "status", "hint", "distance", "bearing"])

    def test_apple_page_places_every_line_in_its_row(self):
        page = read(APPLE / "GS26Watch/CompassPage.swift")
        self.assertIn("CompassLayout.fitted(screen: screen, controls: Self.controls", page)
        self.assertIn(".position(x: CGFloat(item.rect.midX), y: CGFloat(item.rect.midY))", page)
        self.assertIn("CompassLayout.banner(", page)
        # No stacked banners, STALE badge or multi-line hint plate any more.
        self.assertNotIn("StatusBanners()", page)
        self.assertNotIn('Text("STALE")', page)
        self.assertNotIn("mapHints(", page)
        # The buttons use the layout's numbers: both on the right, one step apart.
        self.assertIn("Self.controls.rightMargin", page)
        self.assertIn("CGFloat(Self.controls.step) / 2", page)

    def test_apple_map_pans_inside_the_edges_page_and_the_crown_zooms(self):
        """a750ca3 Mac retest: the crown zoomed the map and every drag moved
        it, so the map page could not be left. An edge swipe now pages
        during the drag (and the page dots page), so the crown zooms again,
        tiles cached or not, and never pages; no scroll or crown indicator."""
        page = read(APPLE / "GS26Watch/CompassPage.swift")
        # A drag inside the map pans it (no pan button or pan mode); an edge
        # swipe changes page through the root pager, once, while dragging.
        self.assertNotIn("panButton", page)
        self.assertNotIn("panMode", page)
        self.assertIn(".highPriorityGesture(", page)
        self.assertIn("MapDrag.route(startX: Double(value.startLocation.x)", page)
        self.assertIn("case .page(let step):", page)
        self.assertIn("if !dragPaged && visible {", page)
        self.assertIn(".onEnded { _ in endDrag() }", page)
        root = read(APPLE / "GS26Watch/RootView.swift")
        self.assertIn("MapDrag.page(tabOrder, from: selection, step: step)", root)
        self.assertIn("CompassPage(visible: visible, actions: page.actions, turnPage: turnPage)", root)
        # The crown zooms, whether or not tiles are cached (always focusable
        # while on screen, the range from the zoom range), and never pages.
        self.assertIn("@State private var crownOffset", page)
        self.assertIn(".digitalCrownRotation($crownOffset, from: crown.lowerBound, through: crown.upperBound, by: 1,", page)
        self.assertIn("MapCamera.crownOffset(crownOffset, fit: fittedZoom(nowMs: currentTimeMs()), range: zoomRange)", page)
        self.assertIn("crownOffset = next", page)
        self.assertNotIn(".focusable(mapAllowed)", page)
        self.assertNotIn("CrownPager", page)
        self.assertNotIn("crownPager", page)
        # No scroll bar and no crown indicator on the map page.
        self.assertIn("MapCrown.showsScrollIndicator(page: .compass)", page)
        self.assertIn(".digitalCrownAccessory(Self.crownIndicator)", page)
        self.assertIn(".scrollIndicators(Self.scrollIndicator)", page)
        self.assertNotIn("ScrollView", page)
        core = read(APPLE / "WatchCore/Sources/WatchCore/MapCamera.swift")
        self.assertNotIn("CrownPager", core)
        self.assertIn("public enum MapCrown", core)
        tests = read(APPLE / "WatchCore/Tests/WatchCoreTests/MapCameraTests.swift")
        self.assertIn("testCrownRangeHasNoDeadTravel", tests)
        self.assertIn("testMapDragPansAndEdgesChangePage", tests)
        self.assertIn("testMapDragRouteSendsEdgeSwipesToThePager", tests)
        self.assertIn("testCrownZoomsTheMapWithOrWithoutTiles", tests)
        self.assertIn("testPageCrownZoomsOnlyTheMapAndHidesItsIndicator", tests)
        self.assertIn('cases("map_drag_route")', tests)
        self.assertIn('cases("crown_zoom")', tests)
        self.assertIn('cases("page_crown")', tests)
        lock = read(APPLE / "WatchCore/Tests/WatchCoreTests/ActionsLockTests.swift")
        self.assertIn("testTheMapPageCrownZoomsWithNoScrollIndicator", lock)

    def test_apple_double_tap_zooms_and_a_turn_by_hand_ends_follow(self):
        page = read(APPLE / "GS26Watch/CompassPage.swift")
        # The double tap comes first, so the single tap (next target) waits for it.
        double = page.index(".onTapGesture(count: 2, coordinateSpace: .named(Self.space))")
        single = page.index(".onTapGesture { selectNext(")
        self.assertLess(double, single)
        self.assertIn("MapCamera.doubleTapLevels", page)
        self.assertIn("camera.moveAbout(levels:", page)
        self.assertIn("camera.rotate(byDeg: deg, headingTrue: heading, from: viewCenter)", page)
        core = read(APPLE / "WatchCore/Sources/WatchCore/MapCamera.swift")
        self.assertNotIn("panMode", core)
        tests = read(APPLE / "WatchCore/Tests/WatchCoreTests/MapCameraTests.swift")
        self.assertIn("testManualTurnEndsFollowButOrientationTapKeepsIt", tests)
        self.assertIn("testDoubleTapZoomsInAtTheFinger", tests)
        self.assertIn('cases("map_drag")', tests)

    def test_wear_map_pans_directly_like_the_apple_watch(self):
        page = read(WEAR / "app/src/main/kotlin/com/ubseds/gs26/wear/ui/CompassPage.kt")
        controls = read(WEAR / "app/src/main/kotlin/com/ubseds/gs26/wear/ui/MapControls.kt")
        core = WEAR / "core/src/main/kotlin/com/ubseds/gs26/wear/core"
        # No pan button or pan mode any more: one finger pans, the edges page.
        for text in (page, controls, read(core / "MapCamera.kt")):
            self.assertNotIn("panMode", text)
            self.assertNotIn("PAN_IDLE", text)
        self.assertNotIn("showPan", controls)
        self.assertIn("MapDrag.kind(", controls)
        self.assertIn("TwoFingers(", controls)
        # Two fingers act about their midpoint; a double tap zooms in at the finger.
        self.assertIn("camera.moveAbout(", page)
        self.assertIn("onDoubleTap = if (showMap)", page)
        self.assertIn("MapCamera.DOUBLE_TAP_LEVELS", page)
        # About the drawn (smoothed) heading, as the map is drawn (SmoothMotion.kt).
        self.assertIn("camera.rotate(deg, drawnHeading, center)", page)
        self.assertIn(".onRotaryScrollEvent", page)
        # Rotary input zooms (core MapCrown), tiles cached or not; it never pages.
        self.assertIn("if (visible) zoomBy(event.verticalScrollPixels.toDouble())", page)
        self.assertIn("MapCrown.rotaryOffset(camera.zoomOffset, px, fitZoom, zoomRange)", page)
        self.assertNotIn("CrownPager", page)
        self.assertNotIn("onTurnPage", page)
        app = read(WEAR / "app/src/main/kotlin/com/ubseds/gs26/wear/ui/WatchApp.kt")
        self.assertNotIn("onTurnPage", app)
        # No scroll or position indicator on the map page.
        for text in (page, app):
            self.assertNotIn("PositionIndicator", text)
            self.assertNotIn("positionIndicator", text)
        self.assertIn("const val ROTARY_PX_PER_LEVEL = 240.0", read(core / "MapGesture.kt"))
        self.assertNotIn("CrownPager", read(core / "MapGesture.kt"))
        gesture = read(core / "MapGesture.kt")
        for needle in ["const val ROTATE_JOIN = 25.0", "const val ZOOM_JOIN_LOG2 = 0.1", "const val PAGE_EDGE = 20.0"]:
            self.assertIn(needle, gesture)
        tests = WEAR / "core/src/test/kotlin/com/ubseds/gs26/wear/core"
        self.assertIn('cases("map_drag")', read(tests / "MapViewVectorsTest.kt"))
        self.assertIn('cases("map_drag_route")', read(tests / "MapViewVectorsTest.kt"))
        self.assertIn('cases("crown_zoom")', read(tests / "MapViewVectorsTest.kt"))
        self.assertIn('cases("page_crown")', read(tests / "MapViewVectorsTest.kt"))
        self.assertIn("theMapPageRotaryZoomsWithNoScrollIndicator", read(tests / "ActionsLockTest.kt"))
        self.assertIn("aPinchTurnsOnlyPast25PxOfArc", read(tests / "MapGestureTest.kt"))
        # The Apple Watch uses the same edge width.
        self.assertIn("public static let pageEdge = 20.0", read(APPLE / "WatchCore/Sources/WatchCore/MapCamera.swift"))

    def test_map_vectors_have_no_pan_mode(self):
        block = json.loads(read(ROOT / "watch/test-vectors.json"))["map_view"]
        self.assertNotIn("pan_mode", json.dumps(block["camera"]))
        names = {c["name"] for c in block["camera"]}
        self.assertIn("rotate by hand goes free and stops following", names)
        self.assertIn("double tap panned away zooms in at the tapped point", names)
        self.assertTrue(block["map_drag"])
        routes = {c["route"] for c in block["map_drag_route"]}
        self.assertEqual(routes, {"map", "previous", "next", "none"})
        self.assertNotIn("crown_pager", block)
        self.assertEqual({c["platform"] for c in block["crown_zoom"]}, {"apple", "wear"})
        # Both watches zoom with nothing cached (the 10-17 range).
        for platform in ("apple", "wear"):
            self.assertTrue(any(c["platform"] == platform and c["min"] == 10.0 and c["max"] == 17.0
                                for c in block["crown_zoom"]), platform)
        kinds = {c["page"]: c for c in block["page_crown"]}
        self.assertTrue(kinds["compass"]["zooms_map"])
        self.assertFalse(kinds["compass"]["scroll_indicator"])
        for name, c in kinds.items():
            if name != "compass":
                self.assertFalse(c["zooms_map"], name)
                self.assertTrue(c["scroll_indicator"], name)

    def test_wear_page_places_every_line_in_its_row(self):
        page = read(WEAR / "app/src/main/kotlin/com/ubseds/gs26/wear/ui/CompassPage.kt")
        self.assertIn("CompassLayout.fitted(\n            screen, MAP_CONTROLS,", page)
        self.assertIn("Modifier.offset(r.x.dp, r.y.dp).size(r.width.dp, r.height.dp)", page)
        self.assertNotIn('"STALE"', page)
        self.assertIn("banners.firstOrNull()", page)
        controls = read(WEAR / "app/src/main/kotlin/com/ubseds/gs26/wear/ui/MapControls.kt")
        # MAP_CONTROLS matches the drawn buttons: 28 dp, 7 dp in from the
        # right, half the 34 dp step above and below the dot (the step keeps
        # the text band as on the Apple Watch).
        for needle in ["CONTROL = 28.dp", "HALF_STEP = 17.dp", "padding(end = 7.dp)"]:
            self.assertIn(needle, controls)
        self.assertIn("size = 28.0, step = 34.0, leftMargin = 5.0, rightMargin = 7.0", page)

    def test_map_text_clears_the_clock_and_the_page_dots(self):
        """watch-feedback-7: the name and status collided with the time and
        "fix 0s" sat on the page dots, because the safe area was read inside
        `.ignoresSafeArea()` (zero). The insets are read outside it, the
        chrome floor applies, the map asks for one short status line at most
        and its text has fixed point sizes (no Dynamic Type growth)."""
        page = read(APPLE / "GS26Watch/CompassPage.swift")
        self.assertIn("GeometryReader { safe in", page)
        self.assertIn("let insets = safe.safeAreaInsets", page)
        self.assertNotIn("geo.safeAreaInsets", page)
        self.assertIn("AppleWatchChrome.top(safeInset: Double(insets.top))", page)
        self.assertIn("AppleWatchChrome.bottom(safeInset: Double(insets.bottom))", page)
        self.assertIn("CompassLayout.mapLines(", page)
        rows = page[page.index("private func row("):page.index("private func mapHint(")]
        for dynamic in [".headline", ".caption2", ".title3", ".footnote"]:
            self.assertNotIn(dynamic, rows)
        wear = read(WEAR / "app/src/main/kotlin/com/ubseds/gs26/wear/ui/CompassPage.kt")
        self.assertIn("CompassLayout.mapLines(", wear)
        tests = read(APPLE / "WatchCore/Tests/WatchCoreTests/ActionsLockTests.swift")
        self.assertIn("testMapTextClearsTheClockAndThePageDots", tests)
        self.assertIn("theMapShowsOneShortStatusLineAtMost",
                      read(WEAR / "core/src/test/kotlin/com/ubseds/gs26/wear/core/CompassLayoutVectorsTest.kt"))

    def test_no_black_map_without_a_line_saying_why(self):
        # When no tile covers the view, the tile hint is the one status line,
        # ahead of "Waiting for watch GPS" (the map is black for want of tiles).
        page = read(APPLE / "GS26Watch/CompassPage.swift")
        # Only a "No compass" notice right after an orientation tap comes first.
        self.assertIn(": tileHint.map { MapHint($0, true) } ?? mapHint(t, user: user)", page)
        wear = read(WEAR / "app/src/main/kotlin/com/ubseds/gs26/wear/ui/CompassPage.kt")
        self.assertIn("val hint = notice ?: tileHint?.let { it to Amber } ?: userHint", wear)

    def test_view_tiles_never_wait_for_a_watch_gps_fix(self):
        """Without a watch fix the map is centred on the selected target (the
        saved ground station), and its tiles are asked for while the page is on
        screen, every few seconds while missing, not only when the view moves;
        a page with no map yet asks for the tiles a map there would need."""
        page = read(APPLE / "GS26Watch/CompassPage.swift")
        self.assertIn("user?.position ?? targetPosition(id, user: user)", page)
        task = page[page.index(".task(id: visible) {"):]
        task = task[:task.index("\n    }\n")]
        self.assertIn("viewTiles.isEmpty ? pendingTiles(nowMs: currentTimeMs()) : viewTiles", task)
        self.assertIn("link.fetchMissingTiles(keys)", task)
        self.assertIn("viewTiles = keys", page)
        pending = page[page.index("private func pendingTiles(nowMs: Int64)"):]
        pending = pending[:pending.index("\n    }\n")]
        self.assertIn("followPoint(selected: target.id, user: user)", pending)
        self.assertNotIn("location.", pending)
        wear = read(WEAR / "app/src/main/kotlin/com/ubseds/gs26/wear/ui/CompassPage.kt")
        # The drawn (gliding) dot, else the target (SmoothMotion.kt, docs/user-motion.md).
        self.assertIn("val mapCenter = camera.viewCenter(drawnUser ?: selectedPos)", wear)
        self.assertIn("val keys = viewTiles.ifEmpty { fallbackTiles }", wear)
        self.assertIn("delay(MAP_TILE_RETRY_MS)", wear)
        self.assertIn("viewTiles = keys", wear)

    def test_watch_fetches_missing_tiles_whenever_a_station_is_known(self):
        """The direct link's token when provisioned, else the station the
        phone's snapshot names (no token): the 4343920 sim check had neither a
        fresh phone nor a provisioned direct link, and the map stayed black."""
        link = read(APPLE / "GS26Watch/PhoneLink.swift")
        fetch = link[link.index("func fetchMissingTiles("):link.index("// MARK: Watch -> phone")]
        self.assertNotIn("shouldPollDirect(", fetch)
        self.assertNotIn("direct.provision", fetch)
        self.assertIn("presence != .active", fetch)
        self.assertIn("let source = tileSource", fetch)
        self.assertIn("direct.fetchTile(key, from: source)", fetch)
        self.assertIn("self.tiles.put(data, key: key", fetch)
        self.assertIn('tileLog.info("direct tile', fetch)
        self.assertIn('tileLog.info("tile fetch skipped:', fetch)
        # With the phone's trust for that station (pinned certificate, else its skip).
        self.assertIn("TileSource.of(provision: direct.provision, stationBase: station?.base,\n"
                      "                             tlsSHA256: station?.tlsSHA256, skipTLS: station?.skipTLS ?? false)", link)
        direct = read(APPLE / "GS26Watch/DirectLink.swift")
        tile = direct[direct.index("func fetchTile("):direct.index("// MARK: Actions")]
        # The token only when the source has one; the outcome is classified in WatchCore.
        self.assertIn("if let token = source.token {", tile)
        self.assertIn("TileFetchOutcome.of(status: status", tile)
        wear = read(WEAR / "app/src/main/kotlin/com/ubseds/gs26/wear/PhoneLink.kt")
        self.assertIn("TileSource.of(direct.state.value.provision, station?.base, station?.tlsSha256, station?.skipTls ?: false)", wear)
        wfetch = wear[wear.index("suspend fun fetchMissingTiles("):]
        wfetch = wfetch[:wfetch.index("\n    }\n")]
        self.assertIn("direct.fetchTile(key, source)", wfetch)
        self.assertNotIn("direct.state.value.provision", wfetch)

    def test_no_map_tiles_line_names_the_missing_path(self):
        page = read(APPLE / "GS26Watch/CompassPage.swift")
        self.assertIn("sources: link.tileSources(nowMs: currentTimeMs()))", page)
        settings = read(APPLE / "GS26Watch/SettingsView.swift")
        self.assertIn("sources: link.tileSources(nowMs: currentTimeMs())", settings)
        self.assertIn("cached: tiles.keys, sources: sources)", settings)
        wear = read(WEAR / "app/src/main/kotlin/com/ubseds/gs26/wear/ui/CompassPage.kt")
        self.assertIn("sources = tileSources,", wear)
        wear_settings = read(WEAR / "app/src/main/kotlin/com/ubseds/gs26/wear/ui/SettingsScreen.kt")
        self.assertIn("link.tileSources(System.currentTimeMillis())", wear_settings)
        vectors = json.loads(read(ROOT / "watch/test-vectors.json"))
        hints = [c["hint"] for c in vectors["tile_sources"]["text"]]
        self.assertIn("No map tiles: phone not reachable, station not set up", hints)
        swift_core = read(APPLE / "WatchCore/Sources/WatchCore/TileSources.swift")
        kotlin_core = read(WEAR / "core/src/main/kotlin/com/ubseds/gs26/wear/core/TileSources.kt")
        for text in ["phone sent none yet", "phone not reachable", "phone not connected to a station",
                     "station not set up", "loading from the station", "station has none here",
                     "station unreachable"]:
            self.assertIn(f'"{text}', swift_core)
            self.assertIn(f'"{text}', kotlin_core)
        # Rust names the station base in every snapshot.
        rust = read(ROOT / "src/telemetry_dashboard/watch_companion/protocol.rs")
        self.assertIn("pub base: String,", rust)
        self.assertIn("base: super::phone_status::station_base(",
                      read(ROOT / "src/telemetry_dashboard/watch_companion/publisher.rs"))


class NoSavedPositionWording(unittest.TestCase):
    """a750ca3 Mac retest: "Saved position" under "Ground station" was bad
    wording. The line under the name shows the distance only when the big
    distance line has no room, otherwise nothing."""

    def test_no_saved_position_line_anywhere_on_the_watches(self):
        paths = [p for base in (APPLE, WEAR) for p in base.rglob("*")
                 if p.suffix in {".swift", ".kt", ".md"} and "build" not in p.parts and ".build" not in p.parts]
        paths += [ROOT / "watch/test-vectors.json", ROOT / "docs/watch-companion.md"]
        for path in paths:
            self.assertNotIn("Saved position", read(path), path)
            self.assertNotIn('"saved position"', read(path), path)

    def test_subtitle_is_the_distance_when_its_line_is_missing(self):
        core = read(APPLE / "WatchCore/Sources/WatchCore/CompassLayout.swift")
        self.assertIn("public static func subtitleText(distance: String?, distanceShown: Bool) -> String?", core)
        self.assertIn("public static func fitted(", core)
        wear = read(WEAR / "core/src/main/kotlin/com/ubseds/gs26/wear/core/CompassLayout.kt")
        self.assertIn("fun subtitleText(distance: String?, distanceShown: Boolean): String?", wear)
        self.assertIn("fun fitted(", wear)
        tests = read(APPLE / "WatchCore/Tests/WatchCoreTests/MapScreenLayoutTests.swift")
        self.assertIn("testSubtitleShowsTheDistanceOnlyWhenTheDistanceLineIsMissing", tests)
        self.assertIn("subtitleShowsTheDistanceOnlyWhenTheDistanceLineIsMissing",
                      read(WEAR / "core/src/test/kotlin/com/ubseds/gs26/wear/core/CompassLayoutVectorsTest.kt"))
        page = read(APPLE / "GS26Watch/CompassPage.swift")
        self.assertIn("CompassLayout.subtitleText(distance: t.distanceM == nil ? nil : t.distanceText,", page)


if __name__ == "__main__":
    unittest.main()
