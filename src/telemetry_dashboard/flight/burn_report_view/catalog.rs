//! The saved-report index. Only the station can establish the outcome of a capture.
use crate::telemetry_dashboard::list_keys;
use dioxus::prelude::*;
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;
use time::OffsetDateTime;

#[derive(Clone, Debug, Default, Deserialize, PartialEq, Serialize)]
#[serde(default)]
pub(crate) struct Card {
    pub id: String,
    pub capture_id: Option<String>,
    capture_label: String,
    status: String,
    simulated: bool,
    created_ms: Option<i64>,
    pub(super) burn_detected: Option<bool>,
    total_impulse_ns: Option<f64>,
    burn_time_s: Option<f64>,
    peak_thrust_n: Option<f64>,
    peak_thrust_kgf: Option<f64>,
    #[serde(
        deserialize_with = "read_preview",
        skip_serializing_if = "Vec::is_empty"
    )]
    curve_preview: Vec<[f64; 2]>,
}

/// An unusable optional preview must leave the rest of the report index readable.
fn read_preview<'de, D: serde::Deserializer<'de>>(input: D) -> Result<Vec<[f64; 2]>, D::Error> {
    let value = serde_json::Value::deserialize(input)?;
    if !value
        .as_array()
        .is_some_and(|items| (2..=32).contains(&items.len()))
    {
        return Ok(Vec::new());
    }
    let points = serde_json::from_value::<Vec<[f64; 2]>>(value).unwrap_or_default();
    if points.iter().flatten().any(|value| !value.is_finite())
        || points.windows(2).any(|pair| pair[1][0] <= pair[0][0])
    {
        return Ok(Vec::new());
    }
    Ok(points)
}

fn fraction(value: f64, low: f64, high: f64) -> f64 {
    if low == high {
        0.5
    } else if (high - low).is_finite() {
        (value - low) / (high - low)
    } else {
        (value * 0.5 - low * 0.5) / (high * 0.5 - low * 0.5)
    }
}

impl Card {
    fn timestamp(&self) -> Option<OffsetDateTime> {
        OffsetDateTime::from_unix_timestamp_nanos(i128::from(self.created_ms?) * 1_000_000).ok()
    }
    fn preview_points(&self) -> Option<String> {
        if self.burn_detected == Some(false) {
            return None;
        }
        let points = &self.curve_preview;
        let first = points.first()?[0];
        let last = points.last()?[0];
        let min = points.iter().map(|p| p[1]).fold(f64::INFINITY, f64::min);
        let max = points
            .iter()
            .map(|p| p[1])
            .fold(f64::NEG_INFINITY, f64::max);
        let coordinates: Vec<_> = points
            .iter()
            .map(|&[time, value]| {
                let x = fraction(time, first, last) * 100.0;
                let y = (1.0 - fraction(value, min, max)) * 32.0;
                format!("{x:.2},{y:.2}")
            })
            .collect();
        Some(coordinates.join(" "))
    }

    fn title(&self) -> &str {
        if self.capture_label.trim().is_empty() {
            &self.id
        } else {
            &self.capture_label
        }
    }
}

fn days(mut cards: Vec<Card>) -> Vec<(String, Vec<Card>)> {
    cards.sort_by(|a, b| b.created_ms.cmp(&a.created_ms).then(a.id.cmp(&b.id)));
    let mut days = BTreeMap::new();
    for card in cards {
        days.entry(card.timestamp().map(|time| time.date()))
            .or_insert_with(Vec::new)
            .push(card);
    }
    days.into_iter()
        .rev()
        .map(|(date, cards)| {
            (
                date.map_or_else(|| "Date unavailable".into(), |date| format!("{date} UTC")),
                cards,
            )
        })
        .collect()
}

#[component]
pub(super) fn Catalog(cards: Vec<Card>, on_open: EventHandler<String>) -> Element {
    rsx! {
        div { class: "gs26-report-grid", "data-saved-report-grid":"", "aria-label":"Saved reports by date",
            for (day_key, (label, rows)) in list_keys::keyed(days(cards), |(label, _)| label.clone()) {
                section { key:"{day_key}",
                    h4 { "data-report-day":"", "{label}" }
                    ul {
                        for (report_key, row) in list_keys::keyed(rows, |row| row.id.clone()) {
                            li { key:"{report_key}",
                                button { r#type:"button", class:"gs-btn gs-btn--ghost", "data-archive-report-id":"{row.id}", "data-burn-report-choice":"{row.id}",
                                    disabled: row.id.trim().is_empty(),
                                    onclick:{ let id=row.id.clone(); move |_| on_open.call(id.clone()) },
                                    strong { "data-burn-choice-title":"", "{row.title()}" }
                                    if let Some(time)=row.timestamp() {
                                        span { "{time.hour():02}:{time.minute():02} UTC" }
                                    }
                                    if super::status_badge(&row.status).is_some() || row.simulated {
                                        span { "data-burn-choice-group":"status",
                                            super::Badges {status:row.status.clone(),simulated:row.simulated}
                                        }
                                    }
                                    match row.burn_detected {
                                        Some(false)=>rsx!{ span { "No burn detected" } },
                                        None=>rsx!{ span { "Burn result unavailable" } },
                                        Some(true)=>rsx!{
                                            span { "Burn detected" }
                                            span { "data-burn-choice-group":"readings",
                                                if let Some(value)=row.total_impulse_ns { span { "Impulse {value} N·s" } }
                                                if let Some(value)=row.burn_time_s { span { "Burn time {value} s" } }
                                            }
                                        },
                                    }
                                    if let Some(points)=row.preview_points() {
                                        svg { class:"gs26-report-preview", view_box:"-1 -1 102 34",
                                            preserve_aspect_ratio:"none", role:"img", "aria-label":"Recorded thrust curve",
                                            polyline { points:"{points}", fill:"none", stroke:"var(--gs-accent)", stroke_width:"2", "vector-effect":"non-scaling-stroke" }
                                        }
                                    }
                                    if row.burn_detected != Some(false) {
                                        if let Some(value)=row.peak_thrust_n { span { "Reported peak {value} N" } }
                                        if let Some(value)=row.peak_thrust_kgf {
                                            span { "Reported peak {value} kgf" }
                                        } else if let Some(value)=row.peak_thrust_n {
                                            span { "Peak {value / 9.80665:.1} kgf" }
                                        }
                                    }
                                }
                            }
                        }
                    }
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn supplied_previews_use_recorded_coordinates_without_guessing_an_outcome() {
        let card: Card =
            serde_json::from_value(json!({"curve_preview": [[10,-2],[11,1],[14,0]]})).unwrap();
        assert_eq!(card.burn_detected, None);
        assert_eq!(
            card.preview_points().as_deref(),
            Some("0.00,32.00 25.00,0.00 100.00,10.67")
        );
        let no_burn = Card {
            burn_detected: Some(false),
            ..card
        };
        assert!(no_burn.preview_points().is_none());
        let flat: Card = serde_json::from_value(json!({"curve_preview":[[0,0],[1,0]]})).unwrap();
        assert_eq!(
            flat.preview_points().as_deref(),
            Some("0.00,16.00 100.00,16.00")
        );
    }

    #[test]
    fn malformed_or_long_previews_leave_catalogue_entries_available() {
        for value in [
            json!(null),
            json!({"points": []}),
            json!([[0, 1]]),
            json!([[0, 1], [1, null]]),
            json!([[0, 1], [0, 2]]),
            json!([[1, 1], [0, 2]]),
            json!((0..33).map(|n| [n, 1]).collect::<Vec<_>>()),
        ] {
            let card: Card =
                serde_json::from_value(json!({"id":"paper", "curve_preview":value})).unwrap();
            assert_eq!(card.id, "paper");
            assert!(card.preview_points().is_none());
        }
    }

    #[test]
    fn sorts_station_dates_with_duplicate_labels_and_keeps_undated_rows() {
        let card = |id: &str, time: Option<i64>| {
            serde_json::from_value(json!({"id":id,"capture_label":"Copy","created_ms":time}))
                .unwrap()
        };
        let groups = days(vec![
            card("a", None),
            card("d", Some(0)),
            card("c", Some(86_400_002)),
            card("b", Some(86_400_003)),
        ]);
        assert_eq!(
            groups
                .iter()
                .map(|(label, _)| label.as_str())
                .collect::<Vec<_>>(),
            ["1970-01-02 UTC", "1970-01-01 UTC", "Date unavailable"]
        );
        assert_eq!(
            groups[0]
                .1
                .iter()
                .map(|c| c.id.as_str())
                .collect::<Vec<_>>(),
            ["b", "c"]
        );
    }

    #[test]
    fn zero_without_a_station_outcome_remains_unknown() {
        for outcome in [None, Some(false), Some(true)] {
            let card: Card = serde_json::from_value(
                json!({"id":"paper","burn_detected":outcome,"total_impulse_ns":0}),
            )
            .unwrap();
            assert_eq!(card.burn_detected, outcome);
            assert_eq!(card.total_impulse_ns, Some(0.));
            assert_eq!(card.peak_thrust_n, None);
            assert_eq!(card.peak_thrust_kgf, None);
        }
    }
}
