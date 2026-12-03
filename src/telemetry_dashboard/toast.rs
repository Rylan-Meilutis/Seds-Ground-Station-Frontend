//! The frame every popup (notification, warning) is drawn in: it slides in,
//! fades out when it is dismissed or its time runs out, and holds still while
//! the operator is using it. Style: `.gs26-toast` in controls.css (rounded
//! with the card radius token, motion off under prefers-reduced-motion).
//!
//! Interaction (pointer hover, a press or touch in progress, keyboard focus
//! inside) pauses the auto-dismiss and cancels a fade already running; when
//! the interaction ends the popup stays at least [`RESUME_MS`] more.
use super::clock::current_wallclock_ms;
use dioxus::prelude::*;

/// Fade-out length; the popup is removed after it.
pub(crate) const FADE_MS: f64 = 280.0;
/// Least time left after an interaction ends.
pub(crate) const RESUME_MS: f64 = 2_000.0;
/// Timer resolution.
const TICK_MS: u32 = 100;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Phase {
    /// Slid in and showing.
    Shown,
    /// Showing again after an interaction stopped a fade (no second slide).
    Resumed,
    Leaving,
    Closed,
}
impl Phase {
    fn key(self) -> &'static str {
        match self {
            Phase::Shown => "shown",
            Phase::Resumed => "resumed",
            Phase::Leaving => "leaving",
            Phase::Closed => "closed",
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Hold {
    Hover,
    Press,
    Focus,
}

/// Pure auto-dismiss timing for one popup.
#[derive(Clone, Debug)]
pub(crate) struct ToastClock {
    remaining_ms: Option<f64>,
    holds: [bool; 3],
    last_ms: f64,
    leaving_since: Option<f64>,
    resumed: bool,
    pub(crate) manual: bool,
}
impl ToastClock {
    /// `ttl_ms` None: stays until dismissed.
    pub(crate) fn new(ttl_ms: Option<u32>, now_ms: f64) -> Self {
        Self {
            remaining_ms: ttl_ms.map(f64::from),
            holds: [false; 3],
            last_ms: now_ms,
            leaving_since: None,
            resumed: false,
            manual: false,
        }
    }
    pub(crate) fn held(&self) -> bool {
        self.holds.iter().any(|h| *h)
    }
    /// An interaction started or ended.
    pub(crate) fn set_hold(&mut self, hold: Hold, on: bool, now_ms: f64) {
        self.advance(now_ms);
        let was_held = self.held();
        self.holds[hold as usize] = on;
        if self.manual {
            return;
        }
        if self.held() && self.leaving_since.take().is_some() {
            // A fade the operator interrupts is cancelled.
            self.resumed = true;
        }
        if was_held && !self.held() {
            self.remaining_ms = self.remaining_ms.map(|left| left.max(RESUME_MS));
        }
    }
    /// The dismiss button: fades out even while it is being pressed.
    pub(crate) fn dismiss(&mut self, now_ms: f64) {
        self.advance(now_ms);
        if !self.manual {
            self.manual = true;
            self.leaving_since = Some(now_ms);
        }
    }
    pub(crate) fn advance(&mut self, now_ms: f64) -> Phase {
        let elapsed = (now_ms - self.last_ms).max(0.0);
        self.last_ms = now_ms;
        if self.leaving_since.is_none()
            && !self.held()
            && let Some(left) = self.remaining_ms.as_mut()
        {
            *left -= elapsed;
            if *left <= 0.0 {
                self.leaving_since = Some(now_ms);
            }
        }
        match self.leaving_since {
            Some(since) if now_ms - since >= FADE_MS => Phase::Closed,
            Some(_) => Phase::Leaving,
            None if self.resumed => Phase::Resumed,
            None => Phase::Shown,
        }
    }
}

fn now_ms() -> f64 {
    current_wallclock_ms() as f64
}

async fn tick() {
    #[cfg(target_arch = "wasm32")]
    gloo_timers::future::TimeoutFuture::new(TICK_MS).await;
    #[cfg(not(target_arch = "wasm32"))]
    tokio::time::sleep(std::time::Duration::from_millis(u64::from(TICK_MS))).await;
}

/// One popup. `on_close(manual)` runs once its fade has finished: `manual`
/// is true for the dismiss button, false for the auto-dismiss.
#[component]
pub(crate) fn ToastFrame(
    /// "info", "warning" or "error": styling and tests only.
    severity: String,
    /// Auto-dismiss after this long; None keeps it until dismissed.
    ttl_ms: Option<u32>,
    dismiss_label: String,
    on_close: EventHandler<bool>,
    #[props(default)] class: String,
    #[props(default)] style: String,
    #[props(default)] role: Option<String>,
    children: Element,
) -> Element {
    let mut clock = use_signal(|| ToastClock::new(ttl_ms, now_ms()));
    let mut phase = use_signal(|| Phase::Shown);
    // Focus a pointer press put on a button is not keyboard focus: it would
    // otherwise hold the popup until the operator clicks elsewhere.
    let mut pointer_focus = use_signal(|| false);
    let mut update = move |change: &dyn Fn(&mut ToastClock, f64)| {
        let now = now_ms();
        let next = {
            let mut c = clock.write();
            change(&mut c, now);
            c.advance(now)
        };
        if *phase.peek() != next && next != Phase::Closed {
            phase.set(next);
        }
    };
    use_future(move || async move {
        loop {
            tick().await;
            let next = clock.write().advance(now_ms());
            if next == Phase::Closed {
                on_close.call(clock.peek().manual);
                break;
            }
            if *phase.peek() != next {
                phase.set(next);
            }
        }
    });
    let held = clock.read().held();
    rsx! {
        div {
            class: "gs26-toast {class}",
            role,
            style: "{style}",
            "data-severity": "{severity}",
            "data-phase": phase().key(),
            "data-held": if held { "true" } else { "false" },
            onpointerenter: move |event: PointerEvent| {
                if event.pointer_type() != "touch" {
                    update(&|c, now| c.set_hold(Hold::Hover, true, now));
                }
            },
            onpointerleave: move |_| update(&|c, now| {
                c.set_hold(Hold::Hover, false, now);
                c.set_hold(Hold::Press, false, now);
            }),
            onpointerdown: move |_| {
                pointer_focus.set(true);
                update(&|c, now| c.set_hold(Hold::Press, true, now));
            },
            onpointerup: move |_| update(&|c, now| c.set_hold(Hold::Press, false, now)),
            onpointercancel: move |_| update(&|c, now| c.set_hold(Hold::Press, false, now)),
            ontouchstart: move |_| update(&|c, now| c.set_hold(Hold::Press, true, now)),
            ontouchend: move |_| update(&|c, now| c.set_hold(Hold::Press, false, now)),
            ontouchcancel: move |_| update(&|c, now| c.set_hold(Hold::Press, false, now)),
            onfocusin: move |_| {
                if !*pointer_focus.peek() {
                    update(&|c, now| c.set_hold(Hold::Focus, true, now));
                }
            },
            onfocusout: move |_| update(&|c, now| c.set_hold(Hold::Focus, false, now)),
            onkeydown: move |_| {
                // Keyboard use inside the popup: its focus now counts.
                pointer_focus.set(false);
                update(&|c, now| c.set_hold(Hold::Focus, true, now));
            },
            {children}
            super::dismiss::DismissButton {
                label: dismiss_label,
                onclick: move |_| update(&|c, now| c.dismiss(now)),
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn auto_dismiss_fades_then_closes() {
        let mut c = ToastClock::new(Some(5_000), 0.0);
        assert_eq!(c.advance(4_900.0), Phase::Shown);
        assert_eq!(c.advance(5_000.0), Phase::Leaving);
        assert_eq!(c.advance(5_000.0 + FADE_MS - 1.0), Phase::Leaving);
        assert_eq!(c.advance(5_000.0 + FADE_MS), Phase::Closed);
        assert!(!c.manual);
    }

    #[test]
    fn interaction_pauses_and_resumes_with_time_left() {
        let mut c = ToastClock::new(Some(5_000), 0.0);
        c.set_hold(Hold::Hover, true, 1_000.0);
        assert_eq!(c.advance(60_000.0), Phase::Shown, "held: never fades");
        c.set_hold(Hold::Hover, false, 60_000.0);
        // 4 s were left when the hover began.
        assert_eq!(c.advance(63_900.0), Phase::Shown);
        assert_eq!(c.advance(64_000.0), Phase::Leaving);
    }

    #[test]
    fn interaction_during_the_fade_cancels_it() {
        let mut c = ToastClock::new(Some(1_000), 0.0);
        assert_eq!(c.advance(1_100.0), Phase::Leaving);
        c.set_hold(Hold::Press, true, 1_150.0);
        assert_eq!(c.advance(9_000.0), Phase::Resumed);
        c.set_hold(Hold::Press, false, 9_000.0);
        assert_eq!(c.advance(9_000.0 + RESUME_MS - 10.0), Phase::Resumed);
        assert_eq!(c.advance(9_000.0 + RESUME_MS), Phase::Leaving);
    }

    #[test]
    fn several_holds_and_no_ttl() {
        let mut c = ToastClock::new(Some(1_000), 0.0);
        c.set_hold(Hold::Focus, true, 0.0);
        c.set_hold(Hold::Hover, true, 0.0);
        c.set_hold(Hold::Hover, false, 10.0);
        assert_eq!(c.advance(5_000.0), Phase::Shown, "focus still holds");
        let mut c = ToastClock::new(None, 0.0);
        assert_eq!(c.advance(1e9), Phase::Shown);
    }

    #[test]
    fn dismiss_fades_even_while_pressed() {
        let mut c = ToastClock::new(None, 0.0);
        c.set_hold(Hold::Press, true, 10.0);
        c.dismiss(20.0);
        assert_eq!(c.advance(30.0), Phase::Leaving);
        c.set_hold(Hold::Hover, true, 40.0);
        assert_eq!(c.advance(20.0 + FADE_MS), Phase::Closed);
        assert!(c.manual);
    }
}
