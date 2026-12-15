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
    burn_detected: Option<bool>,
    total_impulse_ns: Option<f64>,
    burn_time_s: Option<f64>,
    peak_thrust_n: Option<f64>,
    peak_thrust_kgf: Option<f64>,
}

impl Card {
    fn timestamp(&self) -> Option<OffsetDateTime> {
        OffsetDateTime::from_unix_timestamp_nanos(i128::from(self.created_ms?) * 1_000_000).ok()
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
            style { {include_str!("catalog.css")} }
            for (day_key, (label, rows)) in list_keys::keyed(days(cards), |(label, _)| label.clone()) {
                section { key:"{day_key}",
                    h4 { "data-report-day":"", "{label}" }
                    ul {
                        for (report_key, row) in list_keys::keyed(rows, |row| row.id.clone()) {
                            li { key:"{report_key}",
                                button { r#type:"button", class:"gs-btn gs-btn--ghost", "data-archive-report-id":"{row.id}",
                                    disabled: row.id.trim().is_empty(),
                                    onclick:{ let id=row.id.clone(); move |_| on_open.call(id.clone()) },
                                    strong { "{row.title()}" }
                                    if let Some(time)=row.timestamp() {
                                        span { "{time.hour():02}:{time.minute():02} UTC" }
                                    }
                                    if !row.status.trim().is_empty() {
                                        span { class:"gs26-report-state", "{row.status}" }
                                    }
                                    if row.simulated { span { class:"gs26-report-state", "Simulated" } }
                                    match row.burn_detected {
                                        Some(false)=>rsx!{ span { "No burn detected" } },
                                        None=>rsx!{ span { "Burn result unavailable" } },
                                        Some(true)=>rsx!{
                                            span { "Burn detected" }
                                            if let Some(value)=row.total_impulse_ns { span { "Impulse {value} N·s" } }
                                            if let Some(value)=row.burn_time_s { span { "Duration {value} s" } }
                                        },
                                    }
                                    if let Some(value)=row.peak_thrust_n { span { "Reported peak {value} N" } }
                                    if let Some(value)=row.peak_thrust_kgf { span { "Reported peak {value} kgf" } }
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
