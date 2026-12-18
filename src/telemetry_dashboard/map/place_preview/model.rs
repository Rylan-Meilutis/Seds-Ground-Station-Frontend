//! Projection and clipping for the same station tile cache that the chart uses.
//! The viewport is local to the preview. It never changes the main map camera.
use gs_sim_core::map::{MAX_LATITUDE, TILE, from_pixel, to_pixel};
use serde::{Deserialize, Serialize};

pub(super) const W: f64 = 512.0;
pub(super) const H: f64 = 320.0;
fn world(lat: f64, lon: f64) -> (f64, f64) {
    let (x, y) = to_pixel(lat, lon, 0);
    (x / TILE, y / TILE)
}
const LIMIT: u32 = 19;

#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub(super) struct Point {
    pub lat: f64,
    pub lon: f64,
}

impl Point {
    pub fn new(lat: f64, lon: f64) -> Option<Self> {
        crate::geo_position::valid_lat_lon(lat, lon).then_some(Self { lat, lon })
    }

    pub fn parse(lat: &str, lon: &str) -> Result<Self, &'static str> {
        let lat = lat
            .trim()
            .parse()
            .map_err(|_| "Enter a latitude in degrees.")?;
        let lon = lon
            .trim()
            .parse()
            .map_err(|_| "Enter a longitude in degrees.")?;
        if !(-90.0..=90.).contains(&lat) {
            return Err("Latitude must be between −90 and 90 degrees.");
        }
        if !(-180.0..=180.).contains(&lon) {
            return Err("Longitude must be between −180 and 180 degrees.");
        }
        Self::new(lat, lon).ok_or("Choose a location with a valid fix.")
    }

    pub fn text(self) -> String {
        format!("{:.6}°, {:.6}°", self.lat, self.lon)
    }

    pub fn on_map(self) -> bool {
        self.lat.abs() <= MAX_LATITUDE
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub(super) struct Camera {
    x: f64,
    y: f64,
    pub zoom: u32,
    pub showing_device: bool,
}

#[derive(Clone, Debug, PartialEq)]
pub(super) struct Tile {
    pub key: (u32, u32, u32),
    pub left: f64,
    pub top: f64,
}

fn wrap(x: f64) -> f64 {
    (x + 0.5).rem_euclid(1.0) - 0.5
}

impl Camera {
    pub fn at(point: Option<Point>, zoom: u32) -> Self {
        let (x, y) = point.map(|p| world(p.lat, p.lon)).unwrap_or((0.5, 0.5));
        Self {
            x,
            y,
            zoom: zoom.clamp(1, LIMIT),
            showing_device: false,
        }
    }

    pub fn fit(points: &[Point]) -> Self {
        let Some(first) = points.first() else {
            return Self::at(None, 1);
        };
        let (x, y) = world(first.lat, first.lon);
        let (mut left, mut right, mut top, mut bottom) = (x, x, y, y);
        for p in points {
            let (px, py) = world(p.lat, p.lon);
            let px = x + wrap(px - x);
            left = left.min(px);
            right = right.max(px);
            top = top.min(py);
            bottom = bottom.max(py);
        }
        let mut camera = Self {
            x: ((left + right) / 2.).rem_euclid(1.),
            y: (top + bottom) / 2.,
            zoom: 16,
            showing_device: false,
        };
        while camera.zoom > 1
            && ((right - left) * camera.scale() > W - 64.
                || (bottom - top) * camera.scale() > H - 64.)
        {
            camera.zoom -= 1;
        }
        camera
    }

    fn scale(self) -> f64 {
        TILE * f64::from(1u32 << self.zoom)
    }

    pub fn xy(self, point: Point) -> (f64, f64) {
        let (x, y) = world(point.lat, point.lon);
        (
            W / 2. + wrap(x - self.x) * self.scale(),
            H / 2. + (y - self.y) * self.scale(),
        )
    }

    pub fn point(self, fx: f64, fy: f64) -> Option<Point> {
        if !(0.0..=1.).contains(&fx) || !(0.0..=1.).contains(&fy) {
            return None;
        }
        let x = (self.x + (fx - 0.5) * W / self.scale()).rem_euclid(1.);
        let y = self.y + (fy - 0.5) * H / self.scale();
        if !(0.0..=1.).contains(&y) {
            return None;
        }
        let (lat, lon) = from_pixel(x * TILE, y * TILE, 0);
        Point::new(lat, lon).filter(|p| p.on_map())
    }

    pub fn locate(self, point: Point) -> Self {
        Self {
            showing_device: true,
            ..Self::at(Some(point), self.zoom.max(14))
        }
    }

    pub fn zoomed_at(self, selection: Option<Point>, increase: bool) -> Self {
        let zoom = if increase {
            (self.zoom + 1).min(LIMIT)
        } else {
            (self.zoom - 1).max(1)
        };
        match selection.filter(|p| !self.showing_device && p.on_map()) {
            Some(point) => Self::at(Some(point), zoom),
            None => Self { zoom, ..self },
        }
    }

    pub fn tiles(self) -> Vec<Tile> {
        let count = 1i32 << self.zoom;
        let x0 = self.x * f64::from(count) - W / 2. / TILE;
        let y0 = self.y * f64::from(count) - H / 2. / TILE;
        let mut tiles = Vec::with_capacity(9);
        for y in (y0.floor() as i32).max(0)..((y0 + H / TILE).ceil() as i32).min(count) {
            for x in x0.floor() as i32..(x0 + W / TILE).ceil() as i32 {
                tiles.push(Tile {
                    key: (self.zoom, x.rem_euclid(count) as u32, y as u32),
                    left: (f64::from(x) - x0) * TILE,
                    top: (f64::from(y) - y0) * TILE,
                });
            }
        }
        tiles
    }
}

#[derive(Clone, PartialEq, Debug, Serialize, Deserialize)]
pub(super) struct Saved {
    pub name: String,
    pub point: Point,
}

const MAX_PLACES: usize = 100;
impl Saved {
    pub fn new(name: &str, point: Point) -> Option<Self> {
        let name = name.trim();
        if name.is_empty() || name.chars().count() > 80 || name.chars().any(char::is_control) {
            return None;
        }
        Some(Self {
            name: name.into(),
            point: Point::new(point.lat, point.lon)?,
        })
    }

    pub fn read(data: &str) -> Option<Vec<Self>> {
        if data.len() > 65536 {
            return None;
        }
        let entries: Vec<Self> = serde_json::from_str(data).ok()?;
        if entries.len() > MAX_PLACES {
            return None;
        }
        entries
            .into_iter()
            .map(|p| Self::new(&p.name, p.point))
            .collect()
    }

    pub fn add_to(self, places: &mut Vec<Self>) -> Result<(), &'static str> {
        let key = self.name.to_lowercase();
        if let Some(i) = places
            .iter()
            .position(|entry| entry.name.to_lowercase() == key)
        {
            if places[i].point != self.point {
                return Err("That name is already in use. Choose another name.");
            }
            places.remove(i);
        } else if places.len() >= MAX_PLACES {
            return Err("The saved places list is full.");
        }
        places.insert(0, self);
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn rejects_bad_manual_coordinates_and_missing_fix() {
        for (lat, lon) in [
            ("NaN", "12"),
            ("0", "0"),
            ("10", "-181"),
            ("90.1", "0"),
            ("", "1"),
            ("0", "inf"),
        ] {
            assert!(Point::parse(lat, lon).is_err());
        }
        assert!(Point::parse(" 0 ", "45").is_ok());
        assert!(!Point::parse("-89", "10").unwrap().on_map());
    }

    #[test]
    fn preview_fits_both_sides_of_the_date_line_and_keeps_tiles_in_range() {
        let points = [
            Point::new(8., 179.998).unwrap(),
            Point::new(8.0003, -179.998).unwrap(),
        ];
        let cam = Camera::fit(&points);
        assert!(cam.zoom > 10);
        for point in points {
            let (x, y) = cam.xy(point);
            assert!((32.0..=W - 32.).contains(&x));
            let restored = cam.point(x / W, y / H).unwrap();
            assert!((restored.lat - point.lat).abs() < 1e-8);
            assert!((restored.lon - point.lon).abs() < 1e-8);
        }
        assert!(cam.tiles().len() <= 9);
        assert!(
            cam.tiles()
                .iter()
                .all(|t| t.key.1 < (1 << cam.zoom) && t.key.2 < (1 << cam.zoom))
        );
        assert!(cam.point(-0.1, 0.3).is_none());
        assert!(cam.point(0.5, f64::NAN).is_none());
    }

    #[test]
    fn zoom_keeps_the_current_selection_visible() {
        let view = Camera::at(None, 2);
        let point = view.point(0.12, 0.16).unwrap();
        let detail = view.zoomed_at(Some(point), true);
        assert_eq!(detail.zoom, 3);
        assert_eq!(detail.xy(point), (W / 2., H / 2.));
        assert_eq!(view.zoomed_at(None, false), Camera::at(None, 1));
    }

    #[test]
    fn locating_the_viewer_never_zooms_back_to_the_selected_place() {
        let place = Point::new(2., 4.).unwrap();
        let viewer = Point::new(1., 1.).unwrap();
        let fitted = Camera::fit(&[place, viewer]);
        let located = fitted.locate(viewer);
        let detail = located.zoomed_at(Some(place), true);
        assert!(detail.showing_device);
        assert_eq!(detail.xy(viewer), (W / 2., H / 2.));
        assert!(!fitted.showing_device);
        assert_ne!(detail.xy(place), detail.xy(viewer));
    }

    #[test]
    fn named_places_do_not_corrupt_existing_entries() {
        let p = Point::new(5., 14.).unwrap();
        let other = Point::new(6., 18.).unwrap();
        let mut all = vec![];
        Saved::new(" Sample  ", p)
            .unwrap()
            .add_to(&mut all)
            .unwrap();
        assert!(
            Saved::new("sample", other)
                .unwrap()
                .add_to(&mut all)
                .is_err()
        );
        assert_eq!(all.len(), 1);
        assert_eq!(all[0].point, p);
        assert_eq!(
            Saved::read(&serde_json::to_string(&all).unwrap()).unwrap(),
            all
        );
        assert!(Saved::read("[12,3]").is_none());
        assert!(Saved::new("bad\nname", p).is_none());
    }
}
