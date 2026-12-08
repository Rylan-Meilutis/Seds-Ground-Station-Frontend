import Foundation

/// The plain background's grid where no cached tile covers the map
/// (docs/watch-companion.md "Map background", `map_grid` vectors; Wear core
/// `MapGrid` is the same): a line every `stepM` metres, `cellPx` apart on
/// screen, the first ones at (`phaseX`, `phaseY`) px from the view centre in
/// the unturned map (lines at phase + k * cellPx), labelled `label`
/// ("200 m", "500 ft") for the scale under the map.
public struct MapGrid: Equatable {
    public var stepM: Double
    public var cellPx: Double
    public var phaseX: Double
    public var phaseY: Double
    public var label: String

    /// A grid cell at least this wide (px): a few across the watch face.
    public static let minCellPx = 40.0
    private static let ft = 0.3048
    private static let mi = 1609.344
    private static let metricSteps: [(Double, String)] = [
        (10, "10 m"), (20, "20 m"), (50, "50 m"), (100, "100 m"), (200, "200 m"), (500, "500 m"), (1000, "1 km"),
        (2000, "2 km"), (5000, "5 km"), (10_000, "10 km"), (20_000, "20 km"), (50_000, "50 km"), (100_000, "100 km"),
    ]
    private static let imperialSteps: [(Double, String)] = [
        (25 * ft, "25 ft"), (50 * ft, "50 ft"), (100 * ft, "100 ft"), (200 * ft, "200 ft"), (500 * ft, "500 ft"),
        (1000 * ft, "1000 ft"), (0.5 * mi, "0.5 mi"), (mi, "1 mi"), (2 * mi, "2 mi"), (5 * mi, "5 mi"),
        (10 * mi, "10 mi"), (20 * mi, "20 mi"), (50 * mi, "50 mi"),
    ]

    /// The grid for a view, nil without a usable one.
    public static func of(centerLat: Double, centerLon: Double, zoom: Double, metric: Bool,
                          minCellPx: Double = minCellPx) -> MapGrid? {
        guard centerLat.isFinite, centerLon.isFinite, zoom.isFinite else { return nil }
        let scale = MapTiles.tilePx * pow(2.0, zoom)
        let mpp = MapTiles.mercatorCircumferenceM * cos(radians(centerLat)) / scale
        guard mpp > 0 else { return nil }
        let steps = metric ? metricSteps : imperialSteps
        let (stepM, label) = steps.first(where: { $0.0 / mpp >= minCellPx }) ?? steps[steps.count - 1]
        let cell = stepM / mpp
        let t = MapTiles.tileXY(lat: centerLat, lon: centerLon, z: 0)
        func phase(_ world: Double) -> Double { -(world - (world / cell).rounded(.down) * cell) }
        return MapGrid(stepM: stepM, cellPx: cell, phaseX: phase(t.x * scale), phaseY: phase(t.y * scale), label: label)
    }
}
