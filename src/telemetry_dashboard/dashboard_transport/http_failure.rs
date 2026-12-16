//! Plain-language native HTTP failures: which step failed (connect, waiting
//! for the response, reading the body) and why, instead of a raw
//! `reqwest::Error { kind: Decode, … }` debug dump.
//!
//! reqwest reports a body that stops arriving (connection dropped, stall
//! past the timeout) as a *Decode* error because the bytes never reached the
//! decoder. That is a network failure: the body was truncated, nothing was
//! malformed, and the request is retried. Real JSON decode errors are raised
//! later by serde with their own "invalid JSON" text.
use super::link_resilience::{LinkFailure, classify_link_error};

/// The innermost cause of an error chain, e.g. "Network is unreachable (os error 51)".
fn root_cause(error: &(dyn std::error::Error + 'static)) -> String {
    let mut current = error;
    while let Some(next) = current.source() {
        current = next;
    }
    current.to_string()
}

/// Every level of the chain, for classification (hyper hides the io kind in
/// the middle of the chain on some platforms).
fn chain_text(error: &(dyn std::error::Error + 'static)) -> String {
    let mut text = format!("{error} {error:?}");
    let mut current = error;
    while let Some(next) = current.source() {
        text.push(' ');
        text.push_str(&next.to_string());
        current = next;
    }
    text
}

/// `GET /api/recent` failed before any response arrived.
pub(in crate::telemetry_dashboard) fn describe_send_failure(
    route: &str,
    timeout: std::time::Duration,
    error: &reqwest::Error,
) -> String {
    let route = route.split('?').next().unwrap_or(route);
    let cause = root_cause(error);
    let kind = classify_link_error(&chain_text(error));
    if error.is_connect() {
        return match kind {
            LinkFailure::NetworkDown => format!(
                "GET {route}: could not connect, network unreachable (no route to the station: {cause})"
            ),
            LinkFailure::TimedOut => format!("GET {route}: could not connect, connect timed out"),
            _ => format!("GET {route}: could not connect ({cause})"),
        };
    }
    if error.is_timeout() || kind == LinkFailure::TimedOut {
        return format!(
            "GET {route}: no response within {} s",
            timeout.as_secs().max(1)
        );
    }
    match kind {
        LinkFailure::NetworkDown => {
            format!("GET {route}: network unreachable (no route to the station: {cause})")
        }
        LinkFailure::Dropped => {
            format!("GET {route}: connection dropped before the response ({cause})")
        }
        _ => format!("GET {route}: request failed ({cause})"),
    }
}

/// Every cause under reqwest's own "error sending request for url (…)",
/// joined outermost first, e.g. "client error (Connect): invalid peer
/// certificate: UnknownIssuer". Empty when the error has no source.
fn cause_chain(error: &(dyn std::error::Error + 'static)) -> String {
    let mut parts: Vec<String> = Vec::new();
    let mut current = error.source();
    while let Some(next) = current {
        let text = next.to_string();
        if !parts.last().is_some_and(|last| *last == text) {
            parts.push(text);
        }
        current = next.source();
    }
    parts.join(": ")
}

/// A settings write (`PUT /api/…`) failed before any HTTP status arrived:
/// the method, route, failed step and the whole cause chain, so a refused
/// certificate, a reset connection or a timeout reads as itself instead of
/// reqwest's bare "error sending request for url (…)".
pub(in crate::telemetry_dashboard) fn describe_write_failure(
    method: &str,
    route: &str,
    timeout: std::time::Duration,
    error: &reqwest::Error,
) -> String {
    let route = route.split('?').next().unwrap_or(route);
    let chain = cause_chain(error);
    let cause = if chain.is_empty() {
        error.to_string()
    } else {
        chain
    };
    let kind = classify_link_error(&chain_text(error));
    if error.is_timeout() || kind == LinkFailure::TimedOut {
        let step = if error.is_connect() {
            "could not connect"
        } else {
            "no response"
        };
        let note = if error.is_connect() {
            ""
        } else {
            "; the station may still have saved it, reload to check"
        };
        return format!(
            "{method} {route}: {step} within {} s ({cause}){note}",
            timeout.as_secs().max(1)
        );
    }
    if error.is_connect() {
        return format!("{method} {route}: could not connect ({cause})");
    }
    match kind {
        LinkFailure::Dropped => {
            format!("{method} {route}: connection dropped before the response ({cause})")
        }
        _ => format!("{method} {route}: request failed ({cause})"),
    }
}

/// Counts body bytes against Content-Length so a dropped connection is
/// reported as a truncated (retryable) transfer with how far it got.
pub(in crate::telemetry_dashboard) struct BodyRead {
    route: String,
    timeout: std::time::Duration,
    expected: Option<u64>,
    received: u64,
}

impl BodyRead {
    pub(in crate::telemetry_dashboard) fn new(
        route: &str,
        timeout: std::time::Duration,
        expected: Option<u64>,
    ) -> Self {
        Self {
            route: route.split('?').next().unwrap_or(route).to_owned(),
            timeout,
            expected,
            received: 0,
        }
    }

    fn progress(&self) -> String {
        match self.expected {
            Some(expected) => format!("{} of {expected} bytes", self.received),
            None => format!("{} bytes", self.received),
        }
    }

    /// One chunk from `Response::bytes_stream`.
    pub(in crate::telemetry_dashboard) fn chunk<B: AsRef<[u8]>>(
        &mut self,
        chunk: Result<B, reqwest::Error>,
    ) -> Result<B, String> {
        match chunk {
            Ok(bytes) => {
                self.received = self.received.saturating_add(bytes.as_ref().len() as u64);
                Ok(bytes)
            }
            Err(error) => Err(self.failure(&error)),
        }
    }

    /// A whole-body read (`Response::text`) failed after the headers arrived.
    pub(in crate::telemetry_dashboard) fn failure(&self, error: &reqwest::Error) -> String {
        let route = &self.route;
        let progress = self.progress();
        let text = chain_text(error);
        if error.is_timeout() || classify_link_error(&text) == LinkFailure::TimedOut {
            return format!(
                "GET {route}: response body stalled, timed out after {} s with {progress} received (truncated; will retry)",
                self.timeout.as_secs().max(1)
            );
        }
        format!(
            "GET {route}: connection dropped mid-response after {progress} (truncated; will retry): {}",
            root_cause(error)
        )
    }

    /// The stream ended: a short body is a truncated transfer, not a decode error.
    pub(in crate::telemetry_dashboard) fn finish(&self) -> Result<(), String> {
        match self.expected {
            Some(expected) if self.received < expected => Err(format!(
                "GET {}: connection closed after {} (truncated; will retry)",
                self.route,
                self.progress()
            )),
            _ => Ok(()),
        }
    }
}

#[cfg(test)]
#[path = "http_failure_tests.rs"]
mod tests;
