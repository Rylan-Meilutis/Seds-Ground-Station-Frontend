use super::{Clip, ExportOwner, saved_bytes};
use dioxus::prelude::*;
use std::{rc::Rc, sync::Arc};

pub(in crate::telemetry_dashboard::replay) struct StationMedia {
    owner: Rc<ExportOwner>,
    refused: Signal<Option<String>>,
}

#[derive(Clone)]
pub(in crate::telemetry_dashboard::replay) enum SegmentSource {
    Station(Rc<StationMedia>),
    File(Arc<Vec<u8>>),
}

impl PartialEq for SegmentSource {
    fn eq(&self, other: &Self) -> bool {
        match (self, other) {
            (Self::Station(a), Self::Station(b)) => Rc::ptr_eq(a, b),
            (Self::File(a), Self::File(b)) => Arc::ptr_eq(a, b),
            _ => false,
        }
    }
}

impl SegmentSource {
    pub(in crate::telemetry_dashboard::replay) fn station(owner: Rc<ExportOwner>) -> Self {
        Self::Station(Rc::new(StationMedia {
            owner,
            refused: Signal::new(None),
        }))
    }

    pub(in crate::telemetry_dashboard::replay) fn refusal(&self) -> Option<String> {
        match self {
            Self::Station(read) => read.refused.read().clone(),
            Self::File(_) => None,
        }
    }

    pub(in crate::telemetry_dashboard::replay) fn station_allowed(owner: &ExportOwner) -> bool {
        owner.is_current()
            && crate::auth::can_view_data()
            && crate::auth::can_manage_stream()
            && super::super::station_link::local().is_none()
    }

    pub(in crate::telemetry_dashboard::replay) fn current(&self) -> bool {
        match self {
            Self::Station(read) => {
                read.refused.read().is_none() && Self::station_allowed(&read.owner)
            }
            Self::File(_) => true,
        }
    }

    pub(super) async fn bytes(&self, clip: &Clip, limit: usize) -> Result<Vec<u8>, String> {
        match self {
            Self::Station(read) => {
                if let Some(reason) = self.refusal() {
                    return Err(reason);
                }
                let result = saved_bytes(&clip.asset(), read.owner.clone(), limit).await;
                if let Err(error) = &result {
                    // The shared binary reader reports non-success responses as HTTP <status>: <body>.
                    if let Some(body) = error
                        .strip_prefix("HTTP 401: ")
                        .or_else(|| error.strip_prefix("HTTP 403: "))
                    {
                        let reason = refusal(403, body);
                        let mut refused = read.refused;
                        refused.set(Some(reason.clone()));
                        return Err(reason);
                    }
                }
                result
            }
            Self::File(bytes) if bytes.len() <= limit => Ok(bytes.as_ref().clone()),
            Self::File(_) => Err("This segment exceeds the 64 MiB playback limit.".into()),
        }
    }
}

pub(in crate::telemetry_dashboard::replay) fn refusal(status: u16, body: &str) -> String {
    let detail = serde_json::from_str::<serde_json::Value>(body)
        .ok()
        .and_then(|v| {
            v.get("reason")
                .or_else(|| v.get("error"))?
                .as_str()
                .map(str::to_owned)
        });
    if let Some(detail) = detail.filter(|s| !s.trim().is_empty()) {
        return detail;
    }
    match status {
        401 | 403 => "Access to saved cameras was refused.".into(),
        404 => "No video index is available for this recording.".into(),
        _ => "The station could not open the saved video index.".into(),
    }
}
