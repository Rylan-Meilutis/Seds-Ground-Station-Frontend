//! Saved recordings as the station lists them: their sources, flights and frozen snapshots.
use serde::{Deserialize, Serialize};
#[derive(Clone, Debug, Default, Serialize, Deserialize, PartialEq)]
pub struct Recording {
    pub id: String,
    pub bytes: u64,
    pub active: bool,
    #[serde(default)]
    pub kind: Option<String>,
    #[serde(default)]
    pub event_type: Option<String>,
    #[serde(default)]
    pub label: Option<String>,
    #[serde(default)]
    pub start_ms: Option<i64>,
    #[serde(default)]
    pub end_ms: Option<i64>,
}
/// The data a replay reads, as the station names it (`data_source`): kind
/// `board_sd_merged`, `board_sd`, `ground_station`, `attachment` or
/// `fire_archive`, and the label to show.
#[derive(Clone, Debug, Default, Serialize, Deserialize, PartialEq)]
#[serde(default)]
pub struct DataSource {
    pub kind: String,
    pub label: String,
    pub boards: Vec<String>,
}
/// Another source of the same flight.
#[derive(Clone, Debug, Default, Serialize, Deserialize, PartialEq)]
#[serde(default)]
pub struct FlightSource {
    pub replay_id: String,
    pub data_source: DataSource,
}
/// A saved flight with the best data to replay it from
/// (`GET /api/recordings/flights`).
#[derive(Clone, Debug, Default, Serialize, Deserialize, PartialEq)]
#[serde(default)]
pub struct Flight {
    pub capture_id: String,
    pub label: String,
    pub event_type: String,
    pub station_mode: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub simulated: Option<bool>,
    pub window_start_ms: Option<i64>,
    pub window_end_ms: Option<i64>,
    pub replay_id: String,
    pub data_source: DataSource,
    pub alternatives: Vec<FlightSource>,
}
impl Flight {
    /// The best source first, then the others.
    pub fn sources(&self) -> Vec<FlightSource> {
        let mut all = vec![FlightSource {
            replay_id: self.replay_id.clone(),
            data_source: self.data_source.clone(),
        }];
        all.extend(self.alternatives.iter().cloned());
        all
    }
}
#[derive(Clone, Debug, Default, Serialize, Deserialize, PartialEq)]
#[serde(default)]
pub struct Flights {
    pub flights: Vec<Flight>,
    /// The session may put a replay on the stream programme.
    pub can_broadcast: bool,
}
#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
pub struct Snapshot {
    pub upper_id: i64,
    pub start_ms: Option<i64>,
    pub end_ms: Option<i64>,
}
