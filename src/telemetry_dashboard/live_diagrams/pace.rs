//! Pacing for the System overview's updates (and the offline demo's
//! playback): page visibility, a wait for the page to show that runs no
//! timer, and the next animation frame.
//!
//! Browser: `document.visibilityState` directly (a backgrounded tab, a
//! minimised window, a locked phone), a `visibilitychange` listener to wake,
//! and `requestAnimationFrame`, which a hidden page never runs. Native
//! webviews: the dashboard's visibility check, polled twice a second while
//! hidden; frames are not awaited there.

#[cfg(target_arch = "wasm32")]
pub(crate) fn page_visible() -> bool {
    let Some(document) = web_sys::window().and_then(|w| w.document()) else {
        return true;
    };
    js_sys::Reflect::get(
        &document,
        &wasm_bindgen::JsValue::from_str("visibilityState"),
    )
    .ok()
    .and_then(|v| v.as_string())
    .is_none_or(|state| state != "hidden")
}

#[cfg(not(target_arch = "wasm32"))]
pub(crate) fn page_visible() -> bool {
    super::super::dashboard_page_visible()
}

/// Returns once the page is visible: at once when it already is.
#[cfg(target_arch = "wasm32")]
pub(crate) async fn until_visible() {
    use wasm_bindgen::JsValue;
    if page_visible() {
        return;
    }
    thread_local! {
        static WAIT: js_sys::Function = js_sys::Function::new_with_args(
            "resolve",
            "const on = () => { if (document.visibilityState !== 'hidden') { document.removeEventListener('visibilitychange', on); resolve(); } };\
             document.addEventListener('visibilitychange', on); on();",
        );
    }
    let promise = js_sys::Promise::new(&mut |resolve, _reject| {
        WAIT.with(|wait| {
            if wait.call1(&JsValue::NULL, &resolve).is_err() {
                let _ = resolve.call0(&JsValue::NULL);
            }
        });
    });
    let _ = wasm_bindgen_futures::JsFuture::from(promise).await;
}

#[cfg(not(target_arch = "wasm32"))]
pub(crate) async fn until_visible() {
    while !page_visible() {
        tokio::time::sleep(std::time::Duration::from_millis(500)).await;
    }
}

/// The next animation frame, so DOM updates land with the paint (and wait
/// while the page is hidden).
#[cfg(target_arch = "wasm32")]
pub(crate) async fn next_frame() {
    use wasm_bindgen::JsValue;
    let promise = js_sys::Promise::new(&mut |resolve, _reject| {
        let requested = web_sys::window()
            .map(|w| w.request_animation_frame(&resolve).is_ok())
            .unwrap_or(false);
        if !requested {
            let _ = resolve.call0(&JsValue::NULL);
        }
    });
    let _ = wasm_bindgen_futures::JsFuture::from(promise).await;
}

#[cfg(not(target_arch = "wasm32"))]
pub(crate) async fn next_frame() {}
