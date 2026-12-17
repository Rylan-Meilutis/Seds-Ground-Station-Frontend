use super::super::timeline::clock_label;
use crate::telemetry_dashboard::{
    local_station::media::{Kind, Media},
    recording_download::ExportOwner,
    replay::{
        saved_replay::encoded,
        saved_video::{Clip, SegmentSource, read_index},
    },
};
use std::{
    collections::{BTreeMap, BTreeSet},
    rc::Rc,
    sync::atomic::{AtomicUsize, Ordering},
};

static NEXT_INDEX: AtomicUsize = AtomicUsize::new(1);

#[derive(Clone)]
pub(crate) enum CameraCatalog {
    Unavailable(String),
    Ready(Rc<CameraIndex>),
}

impl PartialEq for CameraCatalog {
    fn eq(&self, other: &Self) -> bool {
        match (self, other) {
            (Self::Unavailable(a), Self::Unavailable(b)) => a == b,
            (Self::Ready(a), Self::Ready(b)) => Rc::ptr_eq(a, b),
            _ => false,
        }
    }
}

impl CameraCatalog {
    pub(in crate::telemetry_dashboard::replay::workspace) fn unavailable_reason(
        &self,
    ) -> Option<String> {
        match self {
            Self::Unavailable(reason) => Some(reason.clone()),
            Self::Ready(index) if !index.current() => Some(index.access_notice()),
            Self::Ready(_) => None,
        }
    }

    pub(crate) fn choices(&self) -> Vec<(String, String)> {
        match self {
            Self::Ready(index) if index.current() => index
                .tracks
                .iter()
                .map(|(key, track)| (key.clone(), track.label.clone()))
                .collect(),
            _ => Vec::new(),
        }
    }

    pub(crate) fn ranges(&self) -> BTreeMap<String, String> {
        match self {
            Self::Ready(index) if index.current() => index
                .tracks
                .iter()
                .map(|(key, track)| (key.clone(), track.range_text(index.start_ms, index.end_ms)))
                .collect(),
            _ => BTreeMap::new(),
        }
    }
}

pub(crate) struct CameraIndex {
    pub(super) generation: usize,
    pub(super) start_ms: i64,
    pub(super) end_ms: i64,
    pub(super) tracks: BTreeMap<String, CameraTrack>,
    pub(super) authority: Option<SegmentSource>,
}

pub(super) struct CameraTrack {
    pub(super) label: String,
    segments: Vec<(Clip, SegmentSource)>,
    spans: Vec<Span>,
}

struct Span {
    start: i64,
    end: i64,
    unique: Option<usize>,
}

pub(super) enum Coverage<'a> {
    Playing(&'a Clip, &'a SegmentSource),
    Gap,
    Ambiguous,
}

impl CameraTrack {
    fn range_text(&self, start_ms: i64, end_ms: i64) -> String {
        let mut intervals = Vec::<(i64, i64)>::new();
        for span in self.spans.iter().filter(|span| span.unique.is_some()) {
            let start = span.start.max(start_ms);
            // The cursor is measured in milliseconds and the clip end is exclusive.
            let last = (span.end - 1).min(end_ms);
            if start > last {
                continue;
            }
            if let Some((_, previous)) = intervals.last_mut()
                && previous.saturating_add(1) == start
            {
                *previous = last;
            } else {
                intervals.push((start, last));
            }
        }
        if intervals.is_empty() {
            return "No unambiguous video interval".into();
        }
        intervals
            .into_iter()
            .map(|(start, last)| {
                if start == last {
                    clock_label(start)
                } else {
                    format!("{} – {}", clock_label(start), clock_label(last))
                }
            })
            .collect::<Vec<_>>()
            .join(", ")
    }

    fn index_segments(&mut self) {
        let mut edges = BTreeMap::<i64, Vec<(usize, bool)>>::new();
        for (i, (clip, _)) in self.segments.iter().enumerate() {
            edges.entry(clip.start_ms).or_default().push((i, true));
            edges.entry(clip.end_ms).or_default().push((i, false));
        }
        let mut active = BTreeSet::new();
        let mut edges = edges.into_iter().peekable();
        while let Some((start, updates)) = edges.next() {
            for (i, begins) in updates {
                if begins {
                    active.insert(i);
                } else {
                    active.remove(&i);
                }
            }
            if let Some(&(end, _)) = edges.peek()
                && !active.is_empty()
            {
                let unique = if active.len() == 1 {
                    active.first().copied()
                } else {
                    None
                };
                self.spans.push(Span { start, end, unique });
            }
        }
    }

    pub(super) fn coverage(&self, at_ms: i64) -> Coverage<'_> {
        let first = self.spans.partition_point(|s| s.end <= at_ms);
        let Some(span) = self.spans.get(first).filter(|s| s.start <= at_ms) else {
            return Coverage::Gap;
        };
        let Some(i) = span.unique else {
            return Coverage::Ambiguous;
        };
        let (clip, source) = &self.segments[i];
        Coverage::Playing(clip, source)
    }

    pub(super) fn next_available(&self, at_ms: i64, end_ms: i64) -> Option<i64> {
        let first = self.spans.partition_point(|s| s.start <= at_ms);
        self.spans[first..]
            .iter()
            .take_while(|s| s.start <= end_ms)
            .find(|s| s.unique.is_some())
            .map(|s| s.start)
    }
}

impl CameraIndex {
    pub(super) fn current(&self) -> bool {
        self.authority.as_ref().is_none_or(SegmentSource::current)
    }

    pub(super) fn access_notice(&self) -> String {
        self.authority
            .as_ref()
            .and_then(SegmentSource::refusal)
            .unwrap_or_else(|| "Access to saved cameras changed.".into())
    }

    pub(super) fn default_track(&self, at_ms: i64) -> Option<String> {
        self.tracks
            .iter()
            .find(|(_, track)| matches!(track.coverage(at_ms), Coverage::Playing(..)))
            .or_else(|| self.tracks.first_key_value())
            .map(|(id, _)| id.clone())
    }

    fn make(
        start_ms: i64,
        end_ms: i64,
        clips: impl IntoIterator<Item = (Clip, SegmentSource)>,
        authority: Option<SegmentSource>,
    ) -> CameraCatalog {
        if start_ms < 0 || end_ms < start_ms {
            return CameraCatalog::Unavailable(
                "The saved video has no valid recording interval.".into(),
            );
        }
        let mut tracks = BTreeMap::new();
        for (clip, source) in clips {
            // The endpoint checks its private asset name before returning the index.
            // Local entries refer only to the typed, in-memory MP4 from the selected file.
            if !clip.valid_stream()
                || clip.start_ms < 0
                || clip.end_ms <= clip.start_ms
                || clip.bytes == 0
                || !clip.overlaps_recording(start_ms, end_ms)
                || clip.timing != "name_local_time_and_last_write"
            {
                continue;
            }
            let key = format!("{}:{}", clip.role, clip.stream);
            let track = tracks.entry(key).or_insert_with(|| CameraTrack {
                label: if clip.role == "program" {
                    format!("Main stream · {}", clip.stream)
                } else {
                    clip.stream.clone()
                },
                segments: Vec::new(),
                spans: Vec::new(),
            });
            track.segments.push((clip, source));
        }
        for track in tracks.values_mut() {
            track.index_segments();
        }
        CameraCatalog::Ready(Rc::new(Self {
            generation: NEXT_INDEX.fetch_add(1, Ordering::Relaxed),
            start_ms,
            end_ms,
            tracks,
            authority,
        }))
    }
}

pub(crate) async fn load_station_cameras(recording: &str, owner: Rc<ExportOwner>) -> CameraCatalog {
    if !crate::auth::can_view_data() || !crate::auth::can_manage_stream() {
        return CameraCatalog::Unavailable("Saved video needs data and stream access.".into());
    }
    if recording.is_empty() || !SegmentSource::station_allowed(&owner) {
        return CameraCatalog::Unavailable("The selected recording or its access changed.".into());
    }
    let path = format!("/api/recordings/{}/replay/video", encoded(recording));
    let result = read_index(&path, owner.clone())
        .await
        .and_then(|i| i.checked(recording));
    match result {
        Ok(index) if SegmentSource::station_allowed(&owner) => {
            let source = SegmentSource::station(owner);
            CameraIndex::make(
                index.start_ms,
                index.end_ms,
                index.clips.into_iter().map(|clip| (clip, source.clone())),
                Some(source.clone()),
            )
        }
        Ok(_) => CameraCatalog::Unavailable("The selected recording or its access changed.".into()),
        Err(e) => CameraCatalog::Unavailable(e),
    }
}

pub(crate) fn file_cameras(
    recording: &str,
    start_ms: i64,
    end_ms: i64,
    media: Option<&Media>,
) -> CameraCatalog {
    let Some(media) = media else {
        return CameraCatalog::Unavailable("No video was included in this file.".into());
    };
    if recording.is_empty() {
        return CameraCatalog::Unavailable("This file has no selected recording.".into());
    }
    let clips = media
        .clips
        .iter()
        .filter(|c| {
            c.kind == Kind::Video
                && c.media_type == "video/mp4"
                && c.file.strip_suffix(".mp4").is_some_and(|stem| {
                    !stem.is_empty()
                        && stem.bytes().all(|b| {
                            b.is_ascii_alphanumeric() || matches!(b, b'-' | b'_' | b'.' | b' ')
                        })
                })
                && c.path == format!("media/video/{}/{}", c.stream, c.file)
        })
        .map(|c| {
            let program = media.video["recorded_program_files"]
                .as_array()
                .is_some_and(|files| {
                    files
                        .iter()
                        .any(|f| f["stream"] == c.stream && f["file"] == c.file)
                });
            (
                Clip {
                    stream: c.stream.clone(),
                    file: c.file.clone(),
                    role: if program { "program" } else { "camera" }.into(),
                    start_ms: c.start_ms,
                    end_ms: c.end_ms,
                    timing: c.timing.clone(),
                    bytes: c.body.len() as u64,
                },
                SegmentSource::File(c.body.clone()),
            )
        });
    CameraIndex::make(start_ms, end_ms, clips, None)
}

#[cfg(test)]
#[path = "catalog_tests.rs"]
mod tests;
