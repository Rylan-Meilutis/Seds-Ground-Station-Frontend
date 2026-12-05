//! Vehicle-specific bindings a station names in its layout (`/api/layout`,
//! docs/backend-contract.md section 7): the GPS fix types, names of controls
//! that are not layout buttons, the fill-target fluids and the watch items'
//! channels. [`configure`] sets them whenever a layout is applied (live,
//! cached, demo or replay); anything the layout leaves out keeps the
//! built-in value, which is what a station from before these fields meant.
//! Nothing here is fetched: the layout already carries it.

use super::layout::{
    ChannelStatusBinding, ControlLabel, FillTargetFluidSpec, GpsLayout, LayoutConfig,
    LiveSummaryItem, StandIn, WatchItemBinding,
};
use std::sync::{PoisonError, RwLock};

/// GPS fix types when the layout names none, in preference order: the RF
/// board's `GPS_NAV`, then `GPS_DATA` (the FC, and RF before `GPS_NAV`).
pub(crate) const BUILT_IN_GPS_TYPES: [&str; 4] = ["GPS_NAV", "GPS_DATA", "GPS", "ROCKET_GPS"];
/// `GPS_NAV` (11 values) carries the receiver's fix type at this index:
/// 0 none, 2 2D, 3 3D, 4 GNSS+DR.
const GPS_NAV_FIX_TYPE_INDEX: usize = 9;
/// Fill-target fluids (`/api/fill_targets` keys) when the layout names none.
const BUILT_IN_FLUIDS: [(&str, &str); 2] = [("nitrogen", "Nitrogen"), ("nitrous", "Nitrous")];

struct Bindings {
    gps: Option<GpsLayout>,
    controls: Vec<ControlLabel>,
    watch_items: Vec<WatchItemBinding>,
    live_summary: Vec<LiveSummaryItem>,
    stand_ins: Vec<StandIn>,
    channel_statuses: Vec<ChannelStatusBinding>,
}

static BINDINGS: RwLock<Bindings> = RwLock::new(Bindings {
    gps: None,
    controls: Vec::new(),
    watch_items: Vec::new(),
    live_summary: Vec::new(),
    stand_ins: Vec::new(),
    channel_statuses: Vec::new(),
});

/// Adopts `layout`'s bindings (each absent one reverts to built-in).
pub(crate) fn configure(layout: &LayoutConfig) {
    let mut bindings = BINDINGS.write().unwrap_or_else(PoisonError::into_inner);
    bindings.gps = layout.gps.clone();
    bindings.controls = layout.actions_tab.controls.clone();
    bindings.watch_items = layout.watch_items.clone();
    bindings.live_summary = layout.live_summary.clone();
    bindings.stand_ins = layout.stand_ins.clone();
    bindings.channel_statuses = layout.channel_statuses.clone();
}

/// The layout's stand-ins (channel shown from another board's while silent).
pub(crate) fn stand_ins() -> Vec<StandIn> {
    read(|b| b.stand_ins.clone())
}

#[cfg(test)]
pub(crate) fn set_stand_ins_for_test(stand_ins: Vec<StandIn>) {
    BINDINGS
        .write()
        .unwrap_or_else(PoisonError::into_inner)
        .stand_ins = stand_ins;
}

fn read<T>(f: impl FnOnce(&Bindings) -> T) -> T {
    f(&BINDINGS.read().unwrap_or_else(PoisonError::into_inner))
}

/// Where a GPS fix sits in its row.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct GpsIndices {
    pub lat: usize,
    pub lon: usize,
    pub alt: usize,
}

const BUILT_IN_GPS_INDICES: GpsIndices = GpsIndices {
    lat: 0,
    lon: 1,
    alt: 2,
};

/// A layout GPS binding with at least one named type, else none.
fn named_gps(gps: Option<&GpsLayout>) -> Option<&GpsLayout> {
    gps.filter(|gps| gps.data_types.iter().any(|t| !t.trim().is_empty()))
}

fn gps_types_of(gps: Option<&GpsLayout>) -> Vec<String> {
    match named_gps(gps) {
        Some(gps) => gps
            .data_types
            .iter()
            .map(|t| t.trim())
            .filter(|t| !t.is_empty())
            .map(str::to_owned)
            .collect(),
        None => BUILT_IN_GPS_TYPES.iter().map(|t| (*t).to_owned()).collect(),
    }
}

fn gps_indices_of(gps: Option<&GpsLayout>) -> GpsIndices {
    named_gps(gps).map_or(BUILT_IN_GPS_INDICES, |gps| GpsIndices {
        lat: gps.lat_index,
        lon: gps.lon_index,
        alt: gps.alt_index,
    })
}

/// The data types carrying a GPS fix, in preference order.
pub(crate) fn gps_types() -> Vec<String> {
    read(|b| gps_types_of(b.gps.as_ref()))
}

pub(crate) fn is_gps_type(data_type: &str) -> bool {
    read(|b| match named_gps(b.gps.as_ref()) {
        Some(gps) => gps.data_types.iter().any(|t| t.trim() == data_type),
        None => BUILT_IN_GPS_TYPES.contains(&data_type),
    })
}

/// The fix type a `GPS_NAV` row reports (`None` for other types, or when the
/// row has no such field or it is negative/unknown).
pub(crate) fn gps_nav_fix_type(data_type: &str, values: &[Option<f32>]) -> Option<f32> {
    (data_type == "GPS_NAV")
        .then(|| values.get(GPS_NAV_FIX_TYPE_INDEX).copied().flatten())
        .flatten()
        .filter(|v| v.is_finite() && *v >= 0.0)
}

/// Whether a GPS row's position is usable: a `GPS_NAV` row needs at least a
/// 2D fix; other types (no fix type) always qualify.
pub(crate) fn gps_row_has_position(data_type: &str, values: &[Option<f32>]) -> bool {
    gps_nav_fix_type(data_type, values).is_none_or(|fix| fix >= 2.0)
}

/// Whether a GPS row's altitude is usable: a `GPS_NAV` row needs a 3D fix
/// (a 2D fix has no altitude); other types always qualify.
pub(crate) fn gps_row_has_altitude(data_type: &str, values: &[Option<f32>]) -> bool {
    gps_nav_fix_type(data_type, values).is_none_or(|fix| fix >= 3.0)
}

pub(crate) fn gps_indices() -> GpsIndices {
    read(|b| gps_indices_of(b.gps.as_ref()))
}

fn control_label_in(controls: &[ControlLabel], cmd: &str) -> Option<String> {
    controls
        .iter()
        .find(|c| c.cmd == cmd)
        .map(|c| c.label.trim())
        .filter(|l| !l.is_empty())
        .map(str::to_owned)
}

/// The layout's name for a control that is not a layout button.
pub(crate) fn control_label(cmd: &str) -> Option<String> {
    read(|b| control_label_in(&b.controls, cmd))
}

/// `(id, label)` of each fill-target fluid to edit, in order: the layout's
/// list, else the built-in one.
pub(crate) fn fluids_of(fluids: &[FillTargetFluidSpec]) -> Vec<(String, String)> {
    let named: Vec<_> = fluids
        .iter()
        .filter(|f| !f.id.trim().is_empty())
        .map(|f| {
            let label = if f.label.trim().is_empty() {
                f.id.trim()
            } else {
                f.label.trim()
            };
            (f.id.trim().to_owned(), label.to_owned())
        })
        .collect();
    if named.is_empty() {
        BUILT_IN_FLUIDS
            .iter()
            .map(|(id, label)| ((*id).to_owned(), (*label).to_owned()))
            .collect()
    } else {
        named
    }
}

/// One telemetry channel: `(data_type, sender, index)`.
pub(crate) type Channel = (String, Option<String>, usize);

fn watch_channels_in(items: &[WatchItemBinding], id: &str) -> Option<Vec<Channel>> {
    items.iter().find(|item| item.id == id).map(|item| {
        item.channels
            .iter()
            .map(|c| (c.data_type.clone(), c.sender_id.clone(), c.index))
            .collect()
    })
}

/// The layout's channels for watch item `id`, if it rebinds that item.
pub(crate) fn watch_channels(id: &str) -> Option<Vec<Channel>> {
    read(|b| watch_channels_in(&b.watch_items, id))
}

/// The lock-screen live status readings the station named (none when its
/// layout names none: the app has no built-in list).
/// The layout's status channel for a reading, if it names one
/// (`super::super::sensor_freshness`).
pub(crate) fn channel_status_for(
    data_type: &str,
    sender_id: Option<&str>,
    index: usize,
) -> Option<ChannelStatusBinding> {
    read(|b| channel_status_in(&b.channel_statuses, data_type, sender_id, index))
}

fn channel_status_in(
    statuses: &[ChannelStatusBinding],
    data_type: &str,
    sender_id: Option<&str>,
    index: usize,
) -> Option<ChannelStatusBinding> {
    statuses
        .iter()
        .find(|s| {
            s.data_type == data_type
                && s.index == index
                && s.sender_id
                    .as_deref()
                    .is_none_or(|sender| sender_id.is_none_or(|own| own == sender))
        })
        .cloned()
}

pub(crate) fn live_summary() -> Vec<LiveSummaryItem> {
    read(|b| b.live_summary.clone())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn gps(types: &[&str], indices: (usize, usize, usize)) -> GpsLayout {
        GpsLayout {
            data_types: types.iter().map(|t| (*t).to_owned()).collect(),
            lat_index: indices.0,
            lon_index: indices.1,
            alt_index: indices.2,
        }
    }

    #[test]
    fn gps_binding_comes_from_the_layout_with_the_built_in_types_as_fallback() {
        assert_eq!(
            gps_types_of(None),
            ["GPS_NAV", "GPS_DATA", "GPS", "ROCKET_GPS"]
        );
        assert_eq!(
            gps_indices_of(None),
            GpsIndices {
                lat: 0,
                lon: 1,
                alt: 2
            }
        );
        let other = gps(&["NAV_FIX"], (1, 2, 0));
        assert_eq!(gps_types_of(Some(&other)), ["NAV_FIX"]);
        assert_eq!(
            gps_indices_of(Some(&other)),
            GpsIndices {
                lat: 1,
                lon: 2,
                alt: 0
            }
        );
        // A binding naming no type is no binding.
        let empty = gps(&[" "], (4, 5, 6));
        assert_eq!(gps_types_of(Some(&empty)), BUILT_IN_GPS_TYPES);
        assert_eq!(gps_indices_of(Some(&empty)), BUILT_IN_GPS_INDICES);
    }

    #[test]
    fn gps_nav_rows_need_a_fix_for_position_and_3d_for_altitude() {
        let nav = |fix: f32| {
            let mut v = vec![Some(43.0), Some(-78.0), Some(200.0)];
            v.extend([Some(0.0); 6]);
            v.extend([Some(fix), Some(9.0)]);
            v
        };
        assert!(!gps_row_has_position("GPS_NAV", &nav(0.0)));
        assert!(gps_row_has_position("GPS_NAV", &nav(2.0)));
        assert!(!gps_row_has_altitude("GPS_NAV", &nav(2.0)));
        assert!(gps_row_has_altitude("GPS_NAV", &nav(3.0)));
        assert!(gps_row_has_altitude("GPS_NAV", &nav(4.0)));
        // Unknown (-1) or absent fix types do not hide the fix.
        assert!(gps_row_has_altitude("GPS_NAV", &nav(-1.0)));
        assert!(gps_row_has_position("GPS_NAV", &nav(-1.0)[..3]));
        // GPS_DATA has no fix type: index 9 does not exist or means nothing.
        assert!(gps_row_has_position("GPS_DATA", &nav(0.0)));
        assert_eq!(gps_nav_fix_type("GPS_NAV", &nav(3.0)), Some(3.0));
        assert_eq!(gps_nav_fix_type("GPS_DATA", &nav(3.0)), None);
    }

    #[test]
    fn control_labels_and_fluids_fall_back_to_built_in() {
        let controls = vec![ControlLabel {
            cmd: "ToggleChecklistInterlock".into(),
            label: "Checklists".into(),
        }];
        assert_eq!(
            control_label_in(&controls, "ToggleChecklistInterlock").as_deref(),
            Some("Checklists")
        );
        assert_eq!(control_label_in(&controls, "ToggleSupplyInterlock"), None);
        assert_eq!(
            fluids_of(&[]),
            [
                ("nitrogen".to_owned(), "Nitrogen".to_owned()),
                ("nitrous".to_owned(), "Nitrous".to_owned())
            ]
        );
        let lox = vec![FillTargetFluidSpec {
            id: "lox".into(),
            label: "".into(),
        }];
        assert_eq!(fluids_of(&lox), [("lox".to_owned(), "lox".to_owned())]);
    }

    /// The SEDS layout (GroundStation26 `backend/layout/layout.json`, as the
    /// replay-export contract fixture carries it) names exactly the built-in
    /// values, so a SEDS station looks the same with or without the fields.
    #[test]
    fn the_seds_layout_names_the_built_in_values() {
        let file: serde_json::Value = serde_json::from_str(include_str!(
            "../../../tests/fixtures/backend-contract/replay-export/flight.json"
        ))
        .unwrap();
        let layout: LayoutConfig = serde_json::from_value(file["layout"].clone()).unwrap();
        assert!(layout.gps.is_some() && !layout.watch_items.is_empty());
        assert_eq!(gps_types_of(layout.gps.as_ref()), BUILT_IN_GPS_TYPES);
        assert_eq!(gps_indices_of(layout.gps.as_ref()), BUILT_IN_GPS_INDICES);
        assert_eq!(
            fluids_of(&layout.actions_tab.fill_target_fluids),
            fluids_of(&[])
        );
        // The interlock labels are in the HITL layout only (GroundStation26
        // `layout::vehicle_binding_tests` checks they equal the built-in text);
        // the flight layout names none, so the built-in text stays.
        assert!(layout.actions_tab.controls.is_empty());
        // The DAQ chamber pressure has the station's "No sensor" status.
        let chamber = channel_status_in(
            &layout.channel_statuses,
            "COMBUSTION_CHAMBER_PRESSURE",
            Some("DAQ"),
            0,
        )
        .expect("chamber status binding");
        assert_eq!(chamber.status.data_type, "COMBUSTION_CHAMBER_SENSOR_STATUS");
        assert_eq!(
            chamber.labels.get("1").map(String::as_str),
            Some("No sensor")
        );
        assert!(
            channel_status_in(
                &layout.channel_statuses,
                "COMBUSTION_CHAMBER_PRESSURE",
                Some("HTFP"),
                0
            )
            .is_none()
        );
        // The lock-screen readings are the station's choice, with labels and units.
        assert!(!layout.live_summary.is_empty() && layout.live_summary.len() <= 4);
        assert!(
            layout
                .live_summary
                .iter()
                .all(|item| !item.label.is_empty() && !item.channels.is_empty())
        );
        for item in super::super::watch_companion::registry::ITEMS {
            if let super::super::watch_companion::registry::Source::Telemetry { channels, .. } =
                item.source
            {
                let built_in: Vec<Channel> = channels
                    .iter()
                    .map(|(dt, s, i)| ((*dt).to_owned(), s.map(str::to_owned), *i))
                    .collect();
                assert_eq!(
                    watch_channels_in(&layout.watch_items, item.id),
                    Some(built_in),
                    "{}",
                    item.id
                );
            }
        }
    }
}
