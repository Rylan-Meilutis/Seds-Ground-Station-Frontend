use time::{OffsetDateTime, PrimitiveDateTime, UtcOffset};

/// Use the offset in effect on the recording date, including daylight-saving changes.
pub(super) fn local_timestamp(ms: i64) -> Option<OffsetDateTime> {
    let utc = OffsetDateTime::from_unix_timestamp_nanos(i128::from(ms) * 1_000_000).ok()?;
    #[cfg(target_arch = "wasm32")]
    let seconds = {
        let date = js_sys::Date::new(&wasm_bindgen::JsValue::from_f64(ms as f64));
        let minutes_west = date.get_timezone_offset();
        if !minutes_west.is_finite() {
            return None;
        }
        (-minutes_west * 60.0) as i32
    };
    #[cfg(not(target_arch = "wasm32"))]
    let seconds = {
        use chrono::{Local, TimeZone};
        Local
            .timestamp_millis_opt(ms)
            .single()?
            .offset()
            .local_minus_utc()
    };
    utc.checked_to_offset(UtcOffset::from_whole_seconds(seconds).ok()?)
}

/// Older station recordings encode their UTC start time in the complete file name.
pub(super) fn legacy_timestamp(id: &str) -> Option<OffsetDateTime> {
    let stamp = id
        .strip_prefix("groundstation_recording_")?
        .strip_suffix(".db")?;
    let format = time::macros::format_description!(
        "[year]-[month]-[day]_[hour]-[minute]-[second]_[subsecond digits:3]"
    );
    let utc = PrimitiveDateTime::parse(stamp, format).ok()?.assume_utc();
    local_timestamp(i64::try_from(utc.unix_timestamp_nanos() / 1_000_000).ok()?)
}
