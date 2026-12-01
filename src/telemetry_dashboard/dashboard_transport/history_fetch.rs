//! Recent-row fetches for reseeding and the history receipt clock.
use super::*;

// Live rows use the client's receipt clock, while /api/recent uses the
// backend's wall clock. Align historical receipt times before merging or a
// Pi with a skewed clock loses its entire history at the first live packet.
pub(in crate::telemetry_dashboard) async fn fetch_recent_rows_for_reseed(
    seed: &telemetry_reseed_continuity::Seed,
) -> Result<Vec<TelemetryRow>, String> {
    #[derive(Deserialize)]
    struct HistoryClock {
        utc_ms: i64,
    }
    if !seed.current() {
        return Err("Original reseed owner retired before request".into());
    }
    let before = current_wallclock_ms();
    let clock = http_get_json::<HistoryClock>("/api/system/time").await;
    let after = current_wallclock_ms();
    if !seed.current() {
        return Err("Original reseed owner retired during clock read".into());
    }
    let mut rows = fetch_recent_rows_raw(seed).await?;
    rows.retain(|row| graph_row_allowed(row.timestamp_ms));
    match clock {
        Ok(clock) => {
            let client_ms = before.saturating_add(after.saturating_sub(before) / 2);
            GRAPH_CLOCK_OFFSET_MS.store(client_ms.saturating_sub(clock.utc_ms), Ordering::Relaxed);
            align_history_receipt_clock(&mut rows, clock.utc_ms, client_ms);
        }
        Err(error) => {
            log!("[seed] backend clock unavailable; retaining original history timestamps: {error}")
        }
    }
    // Pre-step server cache rows can be future-dated after an OS correction.
    // They remain in DB/exports, but must not outrank or prune current display data.
    discard_future_display_history(&mut rows, current_wallclock_ms());
    Ok(rows)
}

pub(in crate::telemetry_dashboard) fn discard_future_display_history(
    rows: &mut Vec<TelemetryRow>,
    now_ms: i64,
) {
    rows.retain(|row| telemetry_row_received_ms(row) <= now_ms.saturating_add(1_000));
}

pub(in crate::telemetry_dashboard) fn align_history_receipt_clock(
    rows: &mut [TelemetryRow],
    server_ms: i64,
    client_ms: i64,
) {
    let offset = client_ms.saturating_sub(server_ms);
    for row in rows {
        row.received_timestamp_ms = telemetry_row_received_ms(row).saturating_add(offset);
    }
}

#[cfg(test)]
mod history_clock_tests;

#[cfg(target_arch = "wasm32")]
pub(in crate::telemetry_dashboard) async fn fetch_recent_rows_raw(
    seed: &telemetry_reseed_continuity::Seed,
) -> Result<Vec<TelemetryRow>, String> {
    let mut rows = recording_download::saved_json_in_context::<Vec<TelemetryRow>>(
        "/api/recent?display=true&max_rows=12000",
        seed.http_owner(),
        seed.read_context(),
    )
    .await?;
    normalize_telemetry_rows_for_runtime(&mut rows);
    Ok(rows)
}

#[cfg(not(target_arch = "wasm32"))]
pub(in crate::telemetry_dashboard) async fn fetch_recent_rows_raw(
    seed: &telemetry_reseed_continuity::Seed,
) -> Result<Vec<TelemetryRow>, String> {
    use futures_util::StreamExt;

    let owner = seed.http_owner();
    let context = seed.read_context();
    owner.check()?;
    context.check_current()?;
    let path = "/api/recent?display=true&max_rows=12000".to_string();
    if let Some(reply) = station_link::request("GET", &path, None) {
        if !reply.ok() {
            return Err(format!(
                "HTTP {}: {}",
                reply.status,
                reply.text().chars().take(200).collect::<String>()
            ));
        }
        let mut rows = serde_json::from_slice::<Vec<TelemetryRow>>(&reply.body)
            .map_err(|e| format!("invalid JSON ({e})"))?;
        normalize_telemetry_rows_for_runtime(&mut rows);
        return Ok(rows);
    }
    let base = owner.base().to_owned();
    let url = if base.is_empty() {
        format!("http://localhost:3000{path}")
    } else {
        format!("{base}{path}")
    };
    let (connect_timeout, timeout) = native_http_timeouts(&path);
    let client = auth::build_native_http_client(owner.skip_tls(), connect_timeout, timeout)?;
    let skip_tls = owner.skip_tls();

    let mut request = client.get(url);
    if let Some(token) = owner.token() {
        request = request.bearer_auth(token);
    }
    if let Some(epoch) = context.epoch() {
        request = request.header(station_policy_context::HTTP_EPOCH_HEADER, epoch);
    }
    let response = context.wait(&owner, request.send()).await?.map_err(|e| {
        format!(
            "{} (base={} skip_tls={skip_tls})",
            describe_send_failure(&path, timeout, &e),
            UrlConfig::base_http()
        )
    })?;

    owner.check()?;
    context.check_current()?;
    let status = response.status();
    let content_type = response
        .headers()
        .get(reqwest::header::CONTENT_TYPE)
        .and_then(|v| v.to_str().ok())
        .unwrap_or("")
        .to_ascii_lowercase();
    // Bodies are read chunk by chunk against Content-Length: a connection
    // that drops mid-body is a truncated transfer (retried by the reseed
    // watcher), not the "Decode" error reqwest's text() reports.
    let mut body_read = BodyRead::new(&path, timeout, response.content_length());

    if !status.is_success() {
        let mut body = Vec::new();
        let mut stream = response.bytes_stream();
        while let Some(chunk) = context.wait(&owner, stream.next()).await? {
            body.extend_from_slice(&body_read.chunk(chunk)?);
            if body.len() >= 4096 {
                break;
            }
        }
        let snippet: String = String::from_utf8_lossy(&body).chars().take(200).collect();
        return Err(format!("HTTP {}: {}", status, snippet.trim()));
    }

    context.validate_native_headers(response.headers())?;
    let is_ndjson = content_type.contains("ndjson") || content_type.contains("json-seq");
    if !is_ndjson {
        let mut body = Vec::new();
        let mut stream = response.bytes_stream();
        while let Some(chunk) = context.wait(&owner, stream.next()).await? {
            body.extend_from_slice(&body_read.chunk(chunk)?);
        }
        body_read.finish()?;
        owner.check()?;
        context.check_current()?;
        let mut rows = serde_json::from_slice::<Vec<TelemetryRow>>(&body).map_err(|e| {
            let snippet: String = String::from_utf8_lossy(&body).chars().take(200).collect();
            format!("invalid JSON ({e}): {}", snippet.trim())
        })?;
        normalize_telemetry_rows_for_runtime(&mut rows);
        return Ok(rows);
    }

    let mut rows = Vec::<TelemetryRow>::new();
    let mut buffered = Vec::<u8>::new();
    let mut stream = response.bytes_stream();
    while let Some(chunk) = context.wait(&owner, stream.next()).await? {
        owner.check()?;
        context.check_current()?;
        let chunk = body_read.chunk(chunk)?;
        buffered.extend_from_slice(&chunk);
        while let Some(newline_idx) = buffered.iter().position(|b| *b == b'\n') {
            let line = buffered.drain(..=newline_idx).collect::<Vec<_>>();
            let text = String::from_utf8_lossy(&line);
            let trimmed = text.trim();
            if trimmed.is_empty() {
                continue;
            }
            let mut row = serde_json::from_str::<TelemetryRow>(trimmed).map_err(|e| {
                format!(
                    "invalid NDJSON row ({e}): {}",
                    trimmed.chars().take(200).collect::<String>()
                )
            })?;
            row.refresh_interned_ids();
            if row.received_timestamp_ms == 0 {
                row.received_timestamp_ms = row.timestamp_ms;
            }
            rows.push(row);
        }
    }
    body_read.finish()?;
    owner.check()?;
    context.check_current()?;
    let tail = String::from_utf8_lossy(&buffered);
    let trimmed = tail.trim();
    if !trimmed.is_empty() {
        let mut row = serde_json::from_str::<TelemetryRow>(trimmed).map_err(|e| {
            format!(
                "invalid NDJSON tail ({e}): {}",
                trimmed.chars().take(200).collect::<String>()
            )
        })?;
        row.refresh_interned_ids();
        if row.received_timestamp_ms == 0 {
            row.received_timestamp_ms = row.timestamp_ms;
        }
        rows.push(row);
    }
    Ok(rows)
}
