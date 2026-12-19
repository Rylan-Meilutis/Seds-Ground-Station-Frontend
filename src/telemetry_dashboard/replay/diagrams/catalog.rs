//! A diagram describes the arrangement. Its origin is independent of the timestamped samples.
use crate::telemetry_dashboard::live_diagrams::{
    include,
    topology::{self, Binding, Topology},
};
use crate::telemetry_dashboard::vehicle_geometry::Geometry;
use serde::Deserialize;
use serde_json::Value;
use std::{collections::BTreeSet, rc::Rc};

#[derive(Clone, Debug, Default, PartialEq)]
pub(in crate::telemetry_dashboard) struct Catalog {
    pub origin: &'static str,
    pub views: Rc<Vec<Topology>>,
    pub geometry: Option<Rc<Geometry>>,
}

impl<'de> Deserialize<'de> for Catalog {
    fn deserialize<D: serde::Deserializer<'de>>(d: D) -> Result<Self, D::Error> {
        let value = Value::deserialize(d)?;
        Ok(Self::read(
            &value,
            value["origin"].as_str().unwrap_or_default(),
        ))
    }
}

impl Catalog {
    /// Locally supplied drawing. A file may carry geometry without a drawing.
    pub const APP_TEMPLATE: &'static str = "App mode template";

    pub fn read(value: &Value, origin: &str) -> Self {
        let origin = match origin {
            "capture" => "Layout saved with the recording",
            "export" => "Layout saved at export",
            "mode_template" => "Station mode template",
            _ => return Self::default(),
        };
        let Some(items) = value["diagrams"]
            .as_array()
            .filter(|items| items.len() <= 64)
        else {
            return Self::default();
        };
        let mut ids = BTreeSet::new();
        let mut views = Vec::new();
        for item in items {
            let Ok(view) = serde_json::from_value::<Topology>(wire_topology(item.clone())) else {
                continue;
            };
            if !ids.insert(view.id.clone()) {
                return Self::default();
            }
            if topology::validate(&view).is_ok() {
                views.push(view);
            }
        }
        include::expand(&mut views);
        Self::new(views, origin)
    }

    pub fn app_template(mode: &str) -> Self {
        let id = match mode {
            "normal" | "flight" => "flight",
            "test_fire" => "test_fire",
            "integrated_ground_test" => "ground_test",
            _ => return Self::default(),
        };
        thread_local! {static BUILTINS: Vec<Topology> = topology::bundled();}
        let views = BUILTINS.with(|list| {
            list.iter()
                .filter(|v| v.id == id || v.id == "network")
                .cloned()
                .collect()
        });
        Self::new(views, Self::APP_TEMPLATE)
    }

    fn new(mut views: Vec<Topology>, origin: &'static str) -> Self {
        for view in &mut views {
            // ReadingState can display optional template text/precision. Missing evidence always
            // has one meaning in an archive, including when a label suggests a normal status.
            for reading in &mut view.readings {
                reading.value = measured(&reading.value);
                reading.missing_text = Some("Unknown".into());
                reading.precision = reading.precision.min(9);
            }
            for node in &mut view.nodes {
                node.fallback_psi = None;
                for binding in [&mut node.status, &mut node.level, &mut node.pressure]
                    .into_iter()
                    .flatten()
                {
                    *binding = measured(binding);
                }
            }
            for valve in &mut view.valves {
                valve.command = None;
                if let Some(binding) = &mut valve.state {
                    *binding = measured(binding);
                }
            }
        }
        Self {
            origin,
            views: Rc::new(views),
            geometry: None,
        }
    }

    pub fn sample_types(&self) -> BTreeSet<&str> {
        let mut types = BTreeSet::new();
        for view in self.views.iter() {
            for b in view
                .readings
                .iter()
                .map(|r| &r.value)
                .chain(view.valves.iter().filter_map(|v| v.state.as_ref()))
                .chain(
                    view.nodes
                        .iter()
                        .flat_map(|n| [&n.pressure, &n.level, &n.status])
                        .flatten(),
                )
            {
                if let Some(ty) = b.telemetry.as_deref() {
                    types.insert(ty);
                }
                if b.board.is_some() {
                    types.extend(["REC_NETWORK_STATE", "REC_DIAGNOSTIC_GAP"]);
                }
            }
        }
        types
    }
}

// Constants, assumed telemetry and requested control states cannot supply measured observations.
fn measured(binding: &Binding) -> Binding {
    let mut b = binding.clone();
    b.constant = None;
    b.control = None;
    b.status = None;
    if b.assumed {
        b.telemetry = None;
        b.board = None;
    }
    b
}

// Represent the archive-only "unavailable" binding using the schema's recognized
// status category during validation. measured() removes all status bindings.
fn wire_topology(mut doc: Value) -> Value {
    for (group, fields) in [
        ("nodes", &["pressure", "level", "status"][..]),
        ("valves", &["state"][..]),
        ("readings", &["value"][..]),
        ("edges", &["health"][..]),
    ] {
        for entry in doc
            .get_mut(group)
            .and_then(Value::as_array_mut)
            .into_iter()
            .flatten()
        {
            for field in fields {
                if entry[*field].as_object().is_some_and(|obj| {
                    obj.len() == 1 && obj.get("unavailable").and_then(Value::as_bool) == Some(true)
                }) {
                    entry[*field] = serde_json::json!({"status":"provenance"});
                }
            }
        }
    }
    doc
}
