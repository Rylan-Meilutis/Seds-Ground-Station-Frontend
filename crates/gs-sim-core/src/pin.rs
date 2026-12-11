// Copyright (c) 2026 Rylan Meilutis. SPDX-License-Identifier: GPL-2.0-or-later

//! The pin on the map and its quick set buttons.
//!
//! A position is copied when the button is pressed, so a moving rocket does not move the pin. It has no altitude:
//! that is the one of the ground at the pin, never that of a rocket in the air.

use crate::site::{Place, Source};

/// From this accuracy on a position is called rough. It is still good enough for the air pressure.
const ROUGH_M: f64 = 1000.0;
/// Older than this, a position is shown as the last one, not as the present one.
const OLD_S: u64 = 60;

/// A position as a station, a rocket or this device reports it.
#[derive(Clone, Debug, PartialEq)]
pub struct Fix {
    pub latitude: f64,
    pub longitude: f64,
    pub accuracy_m: Option<f64>,
    /// When it was measured, or saved if somebody typed it.
    pub time: String,
    /// None: somebody typed it, so it has no age. A station reports 0 for those, which would look like a live one.
    pub age_s: Option<u64>,
    /// The sender itself calls it out of date.
    pub stale: bool,
}

impl Fix {
    /// A receiver without a fix often reports 0, 0.
    fn valid(&self) -> bool {
        let (lat, lon) = (self.latitude, self.longitude);
        let zero = lat.abs() < 1e-6 && lon.abs() < 1e-6;
        lat.is_finite() && lon.is_finite() && lat.abs() <= 90.0 && lon.abs() <= 180.0 && !zero
    }
}

/// A quick set button.
#[derive(Clone, Debug, PartialEq)]
pub struct Button {
    pub label: String,
    pub source: Source,
    /// Source and age, or why it cannot be pressed.
    pub note: String,
    pub old: bool,
    fix: Option<Fix>,
}

impl Button {
    /// `fix`: only what this person may already see. Without a button for what they may not.
    pub fn new(label: &str, source: Source, fix: Option<Fix>) -> Self {
        let fix = fix.filter(Fix::valid);
        let old = fix
            .as_ref()
            .is_some_and(|f| f.stale || f.age_s.is_some_and(|s| s > OLD_S));
        let note = match &fix {
            None => "No GPS fix".into(),
            Some(f) => match f.age_s {
                None => "Typed on the station".into(),
                Some(s) if old => format!("Last fix, {} ago", age(s)),
                Some(s) => format!("GPS, {} ago", age(s)),
            },
        };
        Self {
            label: label.into(),
            source,
            note,
            old,
            fix,
        }
    }

    pub fn enabled(&self) -> bool {
        self.fix.is_some()
    }

    /// The pin at this moment.
    pub fn press(&self, now: &str) -> Option<Pin> {
        let fix = self.fix.as_ref()?;
        let typed = fix
            .age_s
            .is_none()
            .then(|| "typed on the station".to_string());
        Some(Pin {
            latitude: fix.latitude,
            longitude: fix.longitude,
            name: (self.source != Source::Device).then(|| self.label.clone()),
            source: self.source,
            from: typed,
            accuracy_m: fix.accuracy_m.filter(|m| m.is_finite() && *m >= 0.0),
            time: fix.time.clone(),
            pressed: Some(now.into()),
            private: self.source == Source::Device,
        })
    }
}

fn age(s: u64) -> String {
    match s {
        0..120 => format!("{s} s"),
        120..7200 => format!("{} min", s / 60),
        7200..172_800 => format!("{} h", s / 3600),
        _ => format!("{} days", s / 86_400),
    }
}

/// The pin on this person's screen. It can be exact. What leaves the screen is [`Pin::weather`] and [`Pin::stored`].
#[derive(Clone, Debug, PartialEq)]
pub struct Pin {
    pub latitude: f64,
    pub longitude: f64,
    pub name: Option<String>,
    pub source: Source,
    pub from: Option<String>,
    pub accuracy_m: Option<f64>,
    pub time: String,
    pub pressed: Option<String>,
    /// It started as this person's own location.
    private: bool,
}

impl Pin {
    /// A click on the map, typed coordinates, a search result or a saved site.
    pub fn chosen(
        latitude: f64,
        longitude: f64,
        name: Option<String>,
        source: Source,
        now: &str,
    ) -> Self {
        Self {
            latitude,
            longitude,
            name,
            source,
            from: None,
            accuracy_m: None,
            time: now.into(),
            pressed: None,
            private: source == Source::Device,
        }
    }

    /// Drags the pin. Near somebody's own location it stays private: a small move must not publish it.
    pub fn drag(&mut self, latitude: f64, longitude: f64, now: &str) {
        let private = self.private;
        *self = Self::chosen(latitude, longitude, None, Source::Map, now);
        if private {
            self.source = Source::Device;
            self.private = true;
        }
    }

    pub fn rough(&self) -> bool {
        self.accuracy_m.is_some_and(|m| m >= ROUGH_M)
    }

    /// Position for the weather, altitude and place name services: rounded to about 1 km.
    pub fn weather(&self) -> (f64, f64) {
        (round(self.latitude, 100.0), round(self.longitude, 100.0))
    }

    /// The ground altitude the run uses. At one's own location it is rounded to 10 m, because an exact altitude narrows
    /// down the place. That changes the air pressure by at most about 0.6 hPa.
    pub fn altitude_m(&self, ground_m: f64) -> f64 {
        if self.private {
            (ground_m / 10.0).round() * 10.0
        } else {
            ground_m
        }
    }

    /// What the run keeps. Other people can open runs, so one's own location is kept only to about 10 km and without a
    /// name. The altitude and the weather are kept beside it, so the run can still be repeated exactly.
    pub fn stored(&self) -> Place {
        let hide = self.private;
        let digits = if hide { 10.0 } else { 10_000.0 };
        Place {
            latitude: round(self.latitude, digits),
            longitude: round(self.longitude, digits),
            name: self.name.clone().filter(|_| !hide),
            source: self.source,
            from: self.from.clone().filter(|_| !hide),
            accuracy_m: self.accuracy_m.filter(|_| !hide),
            time: self.time.clone(),
            fetched: self.pressed.clone(),
        }
    }
}

fn round(x: f64, steps: f64) -> f64 {
    (x * steps).round() / steps
}
