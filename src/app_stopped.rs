//! A notice when the app's own code has stopped (docs/app-stopped-notice.md).
//!
//! The app beats into a page script about once a second. The script is plain
//! JavaScript in the page, outside the app's Rust/Wasm, so it keeps running
//! when the app has crashed (a Wasm panic), its event loop is dead or the
//! native side no longer answers. When the beat has been missing for
//! `STOP_MS` while the page is on screen, it shows a notice: the app has
//! stopped, readings and buttons may be frozen (Abort included), use another
//! device, and how to start it again. The notice goes away by itself when the
//! beat comes back.
//!
//! The notice only shows text. Nothing here sends a command, Abort or any
//! other, on the app's behalf: a client going away never acts on the rocket.
//! The operator's own Abort press is unchanged.

/// How often the app beats.
pub(crate) const BEAT_MS: u64 = 1_000;

/// Runs in the page through a long-lived eval channel. Receives one message
/// per beat and never sends anything. `window.__gs26_app_stopped_native`
/// (set before it runs) picks the native wording, which has no reload button:
/// the page cannot restart the native app's code.
pub(crate) const WATCHDOG_JS: &str = r#"
(async function () {
  const w = window, d = document;
  const generation = (w.__gs26_app_stopped_generation || 0) + 1;
  w.__gs26_app_stopped_generation = generation;
  const native = w.__gs26_app_stopped_native === true;
  // Without a beat for this long, on screen, the app has stopped.
  const STOP_MS = 8000;
  const TICK_MS = 1000;
  // A tick this late means the page itself was paused (background, a long
  // task): the app could not beat either, so the count starts again.
  const LATE_MS = 3000;
  const now = () => performance.now();
  const current = () => w.__gs26_app_stopped_generation === generation;
  const onScreen = () => d.visibilityState !== "hidden";
  let lastBeat = now(), lastTick = now(), notice = null;
  function hide() {
    if (notice) { notice.remove(); notice = null; }
  }
  function line(tag, text, style) {
    const el = d.createElement(tag);
    el.textContent = text;
    el.setAttribute("style", style);
    return el;
  }
  function show() {
    if (notice || !d.body) return;
    notice = d.createElement("div");
    notice.id = "gs26-app-stopped";
    notice.setAttribute("role", "alert");
    // Centred, below the header: the header's own controls stay uncovered.
    notice.setAttribute("style", "position:fixed;left:50%;top:50%;transform:translate(-50%,-50%);z-index:2147483646;width:min(30em,calc(100% - 32px));box-sizing:border-box;padding:18px 20px;border:2px solid #f87171;border-radius:14px;background:#1f0a0a;color:#fde8e8;font:15px/1.45 system-ui,-apple-system,'Segoe UI',Roboto,sans-serif;box-shadow:0 12px 40px rgba(0,0,0,.6)");
    notice.appendChild(line("b", "The app has stopped", "display:block;font-size:18px;margin-bottom:6px;color:#fff"));
    notice.appendChild(line("p", "Readings and buttons on this screen may be frozen, Abort included. Use another device or the station for Abort until the app is back.", "margin:0 0 8px"));
    if (native) {
      notice.appendChild(line("p", "Close the app completely and open it again.", "margin:0"));
    } else {
      notice.appendChild(line("p", "Reload the page to start it again.", "margin:0 0 12px"));
      const reload = line("button", "Reload", "min-height:44px;padding:9px 20px;border:1px solid #f87171;border-radius:10px;background:#3b1111;color:#fff;font:600 14px system-ui,sans-serif;cursor:pointer");
      reload.setAttribute("type", "button");
      reload.addEventListener("click", function () { w.location.reload(); });
      notice.appendChild(reload);
    }
    d.body.appendChild(notice);
  }
  const timer = setInterval(function () {
    if (!current()) { clearInterval(timer); hide(); return; }
    const t = now();
    if (t - lastTick > LATE_MS || !onScreen()) lastBeat = t;
    lastTick = t;
    if (t - lastBeat > STOP_MS) show();
  }, TICK_MS);
  d.addEventListener("visibilitychange", function () {
    if (current() && onScreen()) { lastBeat = now(); lastTick = lastBeat; }
  });
  while (current()) {
    try { await dioxus.recv(); } catch (e) { return; }
    if (!current()) return;
    lastBeat = now();
    hide();
  }
})();
"#;

/// Starts the watchdog for this document and beats into it. `App` calls it
/// once per document.
pub(crate) fn use_app_stopped_notice() {
    use dioxus::prelude::*;
    use_hook(|| {
        let native = cfg!(not(target_arch = "wasm32"));
        let watchdog = document::eval(&format!(
            "window.__gs26_app_stopped_native={native};{WATCHDOG_JS}"
        ));
        spawn(async move {
            loop {
                crate::telemetry_dashboard::sleep_ms(BEAT_MS).await;
                if watchdog.send(true).is_err() {
                    return;
                }
            }
        });
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_watchdog_sends_nothing() {
        for word in [
            "fetch",
            "XMLHttpRequest",
            "WebSocket",
            "sendBeacon",
            "dioxus.send",
            "/api/",
        ] {
            assert!(!WATCHDOG_JS.contains(word), "{word}");
        }
    }

    #[test]
    fn several_beats_fit_in_the_stop_window() {
        let stop_ms: u64 = WATCHDOG_JS
            .split("const STOP_MS = ")
            .nth(1)
            .and_then(|rest| rest.split(';').next())
            .and_then(|value| value.parse().ok())
            .expect("STOP_MS in WATCHDOG_JS");
        assert!(stop_ms >= 5 * BEAT_MS, "{stop_ms}");
    }
}
