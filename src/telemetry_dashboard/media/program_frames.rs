//! Programme frames are stopped before they go away (docs/media-and-dashboard.md).
//!
//! Mission Live, the Stream Manager's monitors and live thumbnails and the
//! clean feed are the programme page (`station_ui/pages/program.html`) in an
//! iframe marked [`FRAME_ATTR`]. Removing a frame should end its document
//! (its `pagehide` stops everything), but nothing is left to that alone:
//! leaving a stream page first tells every programme frame `gs26-program-stop`
//! and waits (briefly) for each `gs26-program-stopped`, so the page has shut
//! its decoders, polls, redraws and audio while it is still attached. A
//! component that drops its frames another way posts the same stop without
//! waiting. Stopping twice is harmless.
use dioxus::prelude::*;
use std::sync::atomic::{AtomicU64, Ordering};

/// Marks a programme iframe; its value is the owning view's id.
pub(crate) const FRAME_ATTR: &str = "data-gs26-program";

/// The view (a `LiveStreamTab`) whose programme frames these are.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) struct Owner(pub u64);

static NEXT_OWNER: AtomicU64 = AtomicU64::new(1);

/// A new owner for this component, given to its children as context.
pub(crate) fn use_owner() -> Owner {
    let owner = use_hook(|| Owner(NEXT_OWNER.fetch_add(1, Ordering::Relaxed)));
    use_context_provider(|| owner);
    owner
}

/// The enclosing view's owner (0 outside one).
pub(crate) fn current_owner() -> Owner {
    try_consume_context::<Owner>().unwrap_or(Owner(0))
}

/// How long leaving waits for the frames to answer.
const STOP_WAIT_MS: u32 = 400;

fn stop_script(owner: Option<Owner>, wait: bool) -> String {
    let selector = match owner {
        Some(Owner(id)) => format!("iframe[{FRAME_ATTR}=\"{id}\"]"),
        None => format!("iframe[{FRAME_ATTR}]"),
    };
    let selector = serde_json::to_string(&selector).unwrap_or_default();
    format!(
        r#"
const frames = [...document.querySelectorAll({selector})].filter(f => f.contentWindow);
const waiting = new Set(frames.map(f => f.contentWindow));
let finished = false, timer = 0;
const onAnswer = e => {{ if (e.data?.type === 'gs26-program-stopped' && waiting.delete(e.source) && !waiting.size) done(); }};
const done = () => {{
  if (finished) return;
  finished = true; clearTimeout(timer); removeEventListener('message', onAnswer);
  if ({wait}) dioxus.send(true);
}};
if ({wait}) {{ addEventListener('message', onAnswer); timer = setTimeout(done, {STOP_WAIT_MS}); }}
for (const frame of frames) {{
  try {{ frame.contentWindow.postMessage({{ type: 'gs26-program-stop' }}, new URL(frame.src, location.href).origin); }} catch (_) {{ waiting.delete(frame.contentWindow); }}
}}
if (!waiting.size || !{wait}) done();
"#
    )
}

/// Stops every programme frame on the page and returns once each answered
/// (or after [`STOP_WAIT_MS`]). Used before leaving a stream page.
pub(crate) async fn stop_all() {
    let mut script = document::eval(&stop_script(None, true));
    let _ = script.recv::<bool>().await;
}

/// Posts the stop to `owner`'s frames without waiting: a view being dropped.
pub(crate) fn stop_owned(owner: Owner) {
    document::eval(&stop_script(Some(owner), false));
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn stop_targets_only_the_owner_frames_and_waits_only_when_asked() {
        let owned = stop_script(Some(Owner(7)), false);
        assert!(owned.contains(r#""iframe[data-gs26-program=\"7\"]""#));
        assert!(owned.contains("if (false) dioxus.send(true)"));
        let all = stop_script(None, true);
        assert!(all.contains(r#""iframe[data-gs26-program]""#));
        assert!(all.contains("timer = setTimeout(done, 400)"));
        assert!(all.contains("removeEventListener('message', onAnswer)"));
    }
}
