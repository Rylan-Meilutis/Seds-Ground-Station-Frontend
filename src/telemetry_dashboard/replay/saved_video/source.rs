use super::{Clip, ExportOwner};
use crate::telemetry_dashboard::recording_download::{ErrorBody, saved_bytes_with_body};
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
                saved_bytes_with_body(&clip.asset(), read.owner.clone(), limit, ErrorBody::Skip)
                    .await
                    .map_err(|error| {
                        let (retire, message) = super::refusal::clip_failure(error);
                        if retire && read.refused.peek().is_none() {
                            let mut refused = read.refused;
                            refused.set(Some(message.to_owned()));
                        }
                        message.to_owned()
                    })
            }
            Self::File(bytes) if bytes.len() <= limit => Ok(bytes.as_ref().clone()),
            Self::File(_) => Err("This segment exceeds the 64 MiB playback limit.".into()),
        }
    }
}
