//! `include` (docs/live-diagrams.md, "Include"): a view takes whole frames of
//! another view instead of repeating them; the ground test's AV bay and
//! station side come from the flight view. The station serves its views
//! expanded (GroundStation `diagrams::expand_includes`); this expands the
//! bundled copies, and anything still carrying `include`, by the same rule,
//! in the same order, so a bundled copy equals the station's.
use super::topology::{Include, Topology, validate};
use std::collections::BTreeSet;

/// Expands every view's `include` in place. A view whose include names an
/// unknown view or frame, or a view that includes others itself, or whose
/// result does not validate, is dropped and reported as `id: problem`.
pub(crate) fn expand(list: &mut Vec<Topology>) -> Vec<String> {
    let sources = list.clone();
    let mut problems = Vec::new();
    list.retain_mut(|view| {
        if view.include.is_empty() {
            return true;
        }
        let include = std::mem::take(&mut view.include);
        let result = include
            .iter()
            .try_for_each(|item| take(view, item, &sources))
            .and_then(|()| validate(view).map_err(|e| e.join("; ")));
        match result {
            Ok(()) => true,
            Err(problem) => {
                problems.push(format!("{}: {problem}", view.id));
                false
            }
        }
    });
    problems
}

fn take(view: &mut Topology, item: &Include, sources: &[Topology]) -> Result<(), String> {
    let source = sources
        .iter()
        .find(|s| s.id == item.view)
        .ok_or_else(|| format!("include: unknown view `{}`", item.view))?;
    if !source.include.is_empty() {
        return Err(format!(
            "include: `{}` includes other views itself",
            item.view
        ));
    }
    if item.frames.is_empty() {
        return Err("include: `frames` must name at least one frame".into());
    }
    let frames = item
        .frames
        .iter()
        .map(|name| {
            source
                .frames
                .iter()
                .find(|f| &f.id == name)
                .cloned()
                .ok_or_else(|| format!("include: `{}` has no frame `{name}`", item.view))
        })
        .collect::<Result<Vec<_>, _>>()?;
    let inside = |x: f32, y: f32| {
        frames
            .iter()
            .any(|f| x >= f.x && x <= f.x + f.w && y >= f.y && y <= f.y + f.h)
    };
    let mut taken: BTreeSet<String> = view
        .fluids
        .iter()
        .map(|i| &i.id)
        .chain(view.frames.iter().map(|i| &i.id))
        .chain(view.nodes.iter().map(|i| &i.id))
        .chain(view.valves.iter().map(|i| &i.id))
        .chain(view.edges.iter().map(|i| &i.id))
        .chain(view.readings.iter().map(|i| &i.id))
        .cloned()
        .collect();
    for frame in frames.iter() {
        if taken.insert(frame.id.clone()) {
            view.frames.push(frame.clone());
        }
    }
    let mut copied = BTreeSet::new();
    for node in source.nodes.iter().filter(|n| inside(n.x, n.y)) {
        if taken.insert(node.id.clone()) {
            copied.insert(node.id.clone());
            view.nodes.push(node.clone());
        }
    }
    for valve in source.valves.iter().filter(|v| inside(v.x, v.y)) {
        if taken.insert(valve.id.clone()) {
            view.valves.push(valve.clone());
        }
    }
    for reading in source.readings.iter().filter(|r| inside(r.x, r.y)) {
        if taken.insert(reading.id.clone()) {
            view.readings.push(reading.clone());
        }
    }
    let nodes: BTreeSet<String> = view.nodes.iter().map(|n| n.id.clone()).collect();
    let valves: BTreeSet<String> = view.valves.iter().map(|v| v.id.clone()).collect();
    for edge in &source.edges {
        if (copied.contains(&edge.from) || copied.contains(&edge.to))
            && nodes.contains(&edge.from)
            && nodes.contains(&edge.to)
            && edge.through.iter().all(|v| valves.contains(v))
            && taken.insert(edge.id.clone())
        {
            view.edges.push(edge.clone());
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::telemetry_dashboard::live_diagrams::topology::{self, When};

    fn view(id: &str) -> Topology {
        topology::bundled()
            .into_iter()
            .find(|t| t.id == id)
            .unwrap()
    }

    /// The bundled ground test carries the flight view's vehicle side,
    /// element for element, shown in and out of a ground test.
    #[test]
    fn the_ground_test_takes_the_flight_views_vehicle_side() {
        let raw = topology::parse(topology::bundled_text("ground_test")).unwrap();
        assert_eq!(raw.include.len(), 1);
        assert!(!raw.nodes.iter().any(|n| n.id == "fc"));
        let (flight, ground) = (view("flight"), view("ground_test"));
        assert!(ground.include.is_empty());
        for id in [
            "fc",
            "imu",
            "baro",
            "gps",
            "drogue",
            "main_chute",
            "av_can",
            "pb",
            "rf",
            "gs",
        ] {
            let node = ground.nodes.iter().find(|n| n.id == id).expect(id);
            assert_eq!(Some(node), flight.nodes.iter().find(|n| n.id == id));
            assert_eq!(node.when, None, "{id}");
        }
        for id in [
            "accel_x",
            "gyro_r",
            "baro_alt",
            "gps_sats",
            "estimator",
            "pyro_drogue",
            "pyro_main",
            "pb_v",
            "av_bay_link",
        ] {
            let reading = ground.readings.iter().find(|r| r.id == id).expect(id);
            assert_eq!(Some(reading), flight.readings.iter().find(|r| r.id == id));
        }
        for id in ["imu_fc", "baro_fc", "gps_rf", "fc_can", "rf_gs", "gs_fill"] {
            assert!(ground.edges.iter().any(|e| e.id == id), "{id}");
        }
        // Its own bay frames relabel the copied area, per the station's IGT flag.
        let bay: Vec<_> = ground
            .frames
            .iter()
            .filter(|f| f.x == 16.0 && f.y == 688.0)
            .collect();
        assert_eq!(bay.len(), 2);
        for frame in bay {
            assert_eq!(
                frame.when,
                Some(if frame.label.contains("SIMULATED") {
                    When::Igt
                } else {
                    When::NotIgt
                })
            );
        }
    }

    #[test]
    fn broken_includes_are_dropped_and_reported() {
        let base = topology::bundled();
        for (edit, needle) in [
            (
                "{\"view\": \"nope\", \"frames\": [\"bay\"]}",
                "unknown view `nope`",
            ),
            (
                "{\"view\": \"flight\", \"frames\": [\"gone\"]}",
                "has no frame `gone`",
            ),
            (
                "{\"view\": \"flight\", \"frames\": []}",
                "at least one frame",
            ),
        ] {
            let text = topology::bundled_text("ground_test").replacen(
                "{\"view\": \"flight\", \"frames\": [\"bay\", \"station\"]}",
                edit,
                1,
            );
            let mut list: Vec<Topology> = base
                .iter()
                .filter(|t| t.id != "ground_test")
                .cloned()
                .collect();
            list.push(topology::parse(&text).unwrap());
            let problems = expand(&mut list);
            assert!(!list.iter().any(|t| t.id == "ground_test"), "{needle}");
            assert!(
                problems[0].starts_with("ground_test: ") && problems[0].contains(needle),
                "{problems:?}"
            );
        }
    }
}
