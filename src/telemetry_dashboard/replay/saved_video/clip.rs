use serde::Deserialize;

#[derive(Clone, Debug, Deserialize, PartialEq)]
pub(in crate::telemetry_dashboard::replay) struct Clip {
    pub stream: String,
    pub file: String,
    pub role: String,
    pub start_ms: i64,
    pub end_ms: i64,
    pub bytes: u64,
    #[serde(default)]
    pub timing: String,
}
impl Clip {
    pub fn covers(&self, at: i64) -> bool {
        self.start_ms <= at && at < self.end_ms
    }
    pub fn overlaps_recording(&self, start: i64, end: i64) -> bool {
        self.covers(start) || (start..=end).contains(&self.start_ms)
    }
    pub fn valid_stream(&self) -> bool {
        let stream = self.stream.as_bytes();
        !stream.is_empty()
            && stream.len() <= 64
            && stream
                .iter()
                .all(|b| b.is_ascii_alphanumeric() || matches!(*b, b'-' | b'_'))
    }
    pub fn valid(&self) -> bool {
        self.valid_stream()
            && self.file.strip_suffix(".mp4").is_some_and(|s| {
                !s.is_empty()
                    && s.len() <= 80
                    && s.bytes()
                        .all(|b| b.is_ascii_digit() || matches!(b, b'-' | b'_'))
            })
            && matches!(self.role.as_str(), "camera" | "program")
            && self.end_ms > self.start_ms
            && self.start_ms >= 0
            && self.bytes > 0
    }
    pub fn asset(&self) -> String {
        format!("/api/media-assets/recordings/{}/{}", self.stream, self.file)
    }
}
#[derive(Clone, Deserialize, PartialEq)]
pub(in crate::telemetry_dashboard::replay) struct Index {
    pub recording: String,
    pub start_ms: i64,
    pub end_ms: i64,
    pub clips: Vec<Clip>,
}
impl Index {
    pub fn checked(mut self, id: &str) -> Result<Self, String> {
        if self.recording != id || self.start_ms < 0 || self.end_ms < self.start_ms {
            return Err("Station returned a different capture or invalid video times.".into());
        }
        self.clips
            .retain(|c| c.valid() && c.overlaps_recording(self.start_ms, self.end_ms));
        self.clips
            .sort_by(|a, b| (a.start_ms, &a.file).cmp(&(b.start_ms, &b.file)));
        Ok(self)
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    fn clip() -> Clip {
        Clip {
            stream: "desk".into(),
            file: "2024-01-01_09-00-00-000000.mp4".into(),
            role: "camera".into(),
            start_ms: 1000,
            end_ms: 2000,
            bytes: 32,
            timing: String::new(),
        }
    }
    #[test]
    fn valid_zero_offset_and_exclusive_end_share_one_saved_clock() {
        let c = clip();
        assert!(c.valid() && c.covers(1000));
        assert!(!c.covers(999) && !c.covers(2000));
    }
    #[test]
    fn differing_capture_or_untrusted_asset_is_never_played() {
        let mut c = clip();
        c.stream = "../elsewhere".into();
        assert!(!c.valid());
        let index = Index {
            recording: "desk".into(),
            start_ms: 1200,
            end_ms: 1999,
            clips: vec![c],
        };
        assert!(index.clone().checked("other").is_err());
        assert!(index.checked("desk").unwrap().clips.is_empty());
    }
}
