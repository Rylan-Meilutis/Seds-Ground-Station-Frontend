use super::Index;
use crate::telemetry_dashboard::{
    incoming_epoch,
    recording_download::{ErrorBody, ExportOwner, SavedBytesError, saved_response_with_body},
};
use std::rc::Rc;

const INDEX_FAILED: &str = "The station could not load the saved video list.";
const CLIP_FAILED: &str = "The saved video clip could not be loaded.";
const SIGN_IN: &str = "Sign in to view saved video.";
const CLIP_DENIED: &str = "The station denied access to this video clip.";

pub(in crate::telemetry_dashboard::replay) fn read_index(
    path: &str,
    owner: Rc<ExportOwner>,
) -> impl std::future::Future<Output = Result<Index, String>> + use<> {
    // Capture the selection and policy before the request's first poll.
    let context = incoming_epoch::context_for_path(path, owner.has_ordinary_policy());
    let request = saved_response_with_body(path, owner.clone(), context, ErrorBody::Skip);
    async move {
        let reply = request.await.map_err(|_| {
            if owner.is_current() {
                INDEX_FAILED
            } else {
                "Recording access changed. Reopen the video."
            }
        })?;
        decode_index(reply.status, &reply.text)
    }
}

fn decode_index(status: u16, body: &str) -> Result<Index, String> {
    match status {
        200..=299 => serde_json::from_str(body)
            .map_err(|_| "The saved video list could not be read.".to_owned()),
        401 => Err(SIGN_IN.into()),
        403 => Err("The station denied access to this recording’s video.".into()),
        404 | 410 => Err("No saved video list is available for this recording.".into()),
        _ => Err(INDEX_FAILED.into()),
    }
}

// Only a denial invalidates the other clips. Never infer a status from
// diagnostic text or show a transport error containing the request address.
pub(super) fn clip_failure(error: SavedBytesError) -> (bool, &'static str) {
    match error {
        SavedBytesError::Http(401, _) => (true, SIGN_IN),
        SavedBytesError::Http(403, _) => (true, CLIP_DENIED),
        SavedBytesError::Http(404 | 410, _) => {
            (false, "This saved video clip is no longer available.")
        }
        SavedBytesError::TooLarge => (false, "This segment exceeds the 64 MiB playback limit."),
        _ => (false, CLIP_FAILED),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn index_status_controls_the_note_even_if_the_body_contains_diagnostics() {
        let body = r#"{"reason":"See https://example.invalid/notebook","debug":"fixture marker"}"#;
        for (status, expected) in [
            (401, SIGN_IN),
            (403, "The station denied access to this recording’s video."),
            (404, "No saved video list is available for this recording."),
            (410, "No saved video list is available for this recording."),
            (503, INDEX_FAILED),
            (200, "The saved video list could not be read."),
        ] {
            assert_eq!(decode_index(status, body).err().as_deref(), Some(expected));
        }
    }

    #[test]
    fn clip_errors_keep_the_response_status_and_discard_remote_text() {
        use SavedBytesError::{Http, Read, TooLarge};
        let missing = (false, "This saved video clip is no longer available.");
        for (error, expected) in [
            (
                Http(401, "HTTP 403: fixture marker".into()),
                (true, SIGN_IN),
            ),
            (
                Http(403, "This clip is unavailable.".into()),
                (true, CLIP_DENIED),
            ),
            (Http(404, "<html>fixture</html>".into()), missing),
            (Http(410, String::new()), missing),
            (
                Http(503, "HTTP 403: fixture marker".into()),
                (false, CLIP_FAILED),
            ),
            (
                Read("HTTP 401: synthetic transport".into()),
                (false, CLIP_FAILED),
            ),
            (
                Read("GET https://example.invalid/notebook".into()),
                (false, CLIP_FAILED),
            ),
            (
                TooLarge,
                (false, "This segment exceeds the 64 MiB playback limit."),
            ),
        ] {
            assert_eq!(clip_failure(error), expected);
        }
    }
}
