//! GroundStation26 `motor_provider.rs`: the motor setup a burn report carries
//! (`Setup`, `MotorFile`) and the `motor_setup_mismatch` check (`mismatch`).
//!
//! The station stamps the setup it is configured with when it computes a
//! report. Offline there is no station configuration: the setup is the one
//! the station stamped into the bundle's own review
//! (`derived/flight_review.json` `motor.report.motor_setup`), the station's
//! setup when it made the bundle. A bundle without one gives reports without
//! `motor_setup`, as a report saved before setups existed reads.
use super::burn::Predicted;
use serde::{Deserialize, Serialize};
use std::cell::RefCell;
use std::rc::Rc;

/// A motor file `{name, sha256, sha256_short}` (+ `derived_from` when the
/// built-in model's file names the motor file it was written from).
/// `sha256_short` is the first [`SHORT_SHA_CHARS`] characters of `sha256`,
/// for display; it is not read back.
#[derive(Clone, Debug, Default, PartialEq, Eq, Deserialize)]
pub struct MotorFile {
    pub name: String,
    #[serde(default)]
    pub sha256: Option<String>,
    #[serde(default)]
    pub derived_from: Option<Box<MotorFile>>,
}

/// Characters of [`MotorFile::sha256_short`].
pub const SHORT_SHA_CHARS: usize = 12;

impl MotorFile {
    /// The first [`SHORT_SHA_CHARS`] characters of the hash, for display.
    pub fn sha256_short(&self) -> Option<&str> {
        self.sha256
            .as_deref()
            .map(|h| h.get(..SHORT_SHA_CHARS).unwrap_or(h))
    }
}

impl Serialize for MotorFile {
    fn serialize<S: serde::Serializer>(&self, s: S) -> Result<S::Ok, S::Error> {
        use serde::ser::SerializeStruct;
        let mut st = s.serialize_struct("MotorFile", 4)?;
        st.serialize_field("name", &self.name)?;
        st.serialize_field("sha256", &self.sha256)?;
        st.serialize_field("sha256_short", &self.sha256_short())?;
        match &self.derived_from {
            Some(from) => st.serialize_field("derived_from", from)?,
            None => st.skip_field("derived_from")?,
        }
        st.end()
    }
}

/// The motor setup a prediction uses: provider, motor file and grain, or why
/// there is none (`refusal`). Every field is the station's value as given.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Setup {
    pub provider: String,
    pub provider_label: String,
    pub motor: Option<MotorFile>,
    pub grain: Option<String>,
    /// The grain's plain label, else its name.
    pub grain_label: Option<String>,
    pub grain_source: Option<String>,
    /// The purpose of the station mode (`static_fire` or `flight`).
    pub purpose: Option<String>,
    /// Where the motor came from: `setting`, `station_default` or `only_motor`.
    pub motor_source: Option<String>,
    /// Why this motor, for the operator.
    pub motor_reason: Option<String>,
    /// Why no prediction can be made with this setup.
    pub refusal: Option<String>,
}

/// The setup in a station review document (`motor.report.motor_setup`), if
/// it has one.
pub(crate) fn from_review(review: &serde_json::Value) -> Option<Setup> {
    serde_json::from_value(review.pointer("/motor/report/motor_setup")?.clone()).ok()
}

thread_local! {
    static SETUP: RefCell<Option<Rc<Setup>>> = const { RefCell::new(None) };
}

/// Sets the setup the reports computed on this thread carry (the station's
/// `current_setup`).
pub(crate) fn use_setup(setup: Option<Rc<Setup>>) {
    SETUP.with(|s| *s.borrow_mut() = setup);
}

/// The setup set by [`use_setup`].
pub(crate) fn current_setup() -> Option<Rc<Setup>> {
    SETUP.with(|s| s.borrow().clone())
}

/// Why a prediction does not match the stamped setup (another provider,
/// motor file or motor file version, or grain), or `None`.
pub fn mismatch(stamped: &Setup, p: &Predicted) -> Option<String> {
    let mut diffs = Vec::new();
    if let Some(provider) = p.provider.as_deref()
        && !stamped.provider.is_empty()
        && stamped.provider != provider
    {
        diffs.push(format!(
            "provider {} at the capture, {} for the prediction",
            stamped.provider_label,
            p.provider_label.as_deref().unwrap_or(provider)
        ));
    }
    if let (Some(a), Some(b)) = (&stamped.motor, &p.motor_file) {
        if a.name != b.name {
            diffs.push(format!(
                "motor file {} at the capture, {} for the prediction",
                a.name, b.name
            ));
        } else if a.sha256.is_some() && b.sha256.is_some() && a.sha256 != b.sha256 {
            diffs.push(format!(
                "motor file {} changed since the capture (version {} then, {} now)",
                a.name,
                short(a.sha256.as_deref()),
                short(b.sha256.as_deref())
            ));
        }
    }
    if let Some(g) = &stamped.grain
        && g != &p.grain
    {
        diffs.push(format!(
            "grain {g} at the capture, {} for the prediction",
            p.grain
        ));
    }
    (!diffs.is_empty()).then(|| {
        format!(
            "The prediction does not use the motor setup of the capture: {}.",
            diffs.join("; ")
        )
    })
}

fn short(sha: Option<&str>) -> &str {
    sha.and_then(|s| s.get(..12)).unwrap_or("unknown")
}
