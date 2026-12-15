//! Supply valve press/hold gestures.
use super::*;

// Older or custom layouts may omit the GSE sequence buttons. Each is added
// only when the station's action policy lists its command, so a vehicle
// without these sequences never shows them.
pub(super) fn ensure_sequence_actions(
    actions: &mut Vec<ActionSpec>,
    theme: &ThemeConfig,
    policy: &ActionPolicyMsg,
) {
    for (cmd, label) in [
        ("ValveSelfTest", "Valve self-test"),
        ("NitrogenTest", "Nitrogen test"),
        ("StartFill", "Start fill"),
        ("PauseFill", "Pause fill"),
        ("CancelFill", "Cancel fill"),
        ("Turbocharge", "Supercharge"),
        // Full fill and dump test (test fire, testing and HITL stations
        // only offer these; GroundStation26 docs/backend/fill-dump-test.md).
        ("StartFillDumpTest", "Fill and dump test"),
        ("OpenDumpForTest", "Open Dump and Vent"),
        ("EndFillDumpTest", "End fill and dump test"),
    ] {
        let offered = policy.controls.iter().any(|control| control.cmd == cmd);
        if offered && !actions.iter().any(|action| action.cmd == cmd) {
            actions.push(serde_json::from_value::<ActionSpec>(serde_json::json!({"cmd":cmd,"label":label,"group":"GSE sequence actions","section":"sequences","border":theme.border,"bg":theme.panel_background_alt,"fg":theme.text_primary})).expect("valid GSE action specification"));
        }
    }
}

// The main supply control also owns idempotent closing. Unknown/pending feedback
// must never turn a click into an inferred Open request.
pub(super) fn supply_dispatch_command(cmd: &str, observed: Option<bool>) -> &str {
    match (cmd, observed) {
        ("Nitrogen", Some(false)) | ("Nitrous", Some(false)) => cmd,
        ("Nitrogen", _) => "NitrogenClose",
        ("Nitrous", _) => "NitrousClose",
        _ => cmd,
    }
}

/// A press that came too early to mean Open says this in the button.
pub(super) const CLOSED_NOTICE: &str = "Closed. Press again to open.";
/// A held Close that was lost with its card, because the valve's state was not
/// known the whole time.
pub(super) const CLOSE_LOST_NOTICE: &str = "Close not sent: valve state unknown. Press again.";
/// The board reports closed within 2 to 72 ms of a Close (recordings of 2026),
/// so the second tap of a double tap already finds the Open button.
const OPEN_SHOWN_MS: f64 = 1_000.;
pub(super) const CLOSED_NOTICE_MS: u64 = 3_000;

/// Since when each supply button has shown Open without interruption. Only the
/// buttons of the latest drawing are kept: hidden ones start again.
#[derive(Clone, Default)]
pub(super) struct OpenShown(std::rc::Rc<std::cell::RefCell<BTreeMap<String, f64>>>);
impl OpenShown {
    /// Starts a drawing of the page; returns the previous one for `drawn`.
    pub(super) fn begin(&self) -> BTreeMap<String, f64> {
        std::mem::take(&mut *self.0.borrow_mut())
    }
    pub(super) fn drawn(&self, before: &BTreeMap<String, f64>, base: &str, cmd: &str, now_ms: f64) {
        if base == cmd {
            let since = before.get(base).copied().unwrap_or(now_ms);
            self.0.borrow_mut().insert(base.into(), since);
        }
    }
    /// Whether a press that starts now is too early to mean Open. Close never is.
    pub(super) fn too_early(&self, base: &str, cmd: &str, now_ms: f64) -> bool {
        base == cmd
            && !self
                .0
                .borrow()
                .get(base)
                .is_some_and(|since| now_ms - since >= OPEN_SHOWN_MS)
    }
}

pub(super) fn redundant_supply_close(cmd: &str) -> bool {
    matches!(cmd, "NitrogenClose" | "NitrousClose")
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum SupplyGestureOrigin {
    Pointer {
        id: i32,
        touch_companion_pending: bool,
    },
    Touch,
    Keyboard,
}

impl SupplyGestureOrigin {
    pub(super) fn is_companion(self, next: Self) -> bool {
        matches!(
            (self, next),
            (
                Self::Pointer {
                    touch_companion_pending: true,
                    ..
                },
                Self::Touch
            )
        )
    }
    pub(super) fn owns_pointer(self, id: i32) -> bool {
        matches!(self, Self::Pointer { id: original, .. } if original == id)
    }
    pub(super) fn finish_pointer(&mut self, id: i32) {
        if let Self::Pointer {
            id: original,
            touch_companion_pending,
        } = self
            && *original == id
        {
            *touch_companion_pending = false;
        }
    }
}

#[derive(Clone)]
pub(super) enum SupplyGesture {
    Armed {
        base: String,
        command: String,
        started_ms: f64,
        origin: SupplyGestureOrigin,
        /// Started before Open had been shown long enough: sends nothing.
        early: bool,
        owner: Option<std::rc::Rc<super::super::recording_download::ExportOwner>>,
    },
    Cancelled,
}

impl SupplyGesture {
    pub(super) fn current(&self, base: &str, command: &str, now_ms: f64) -> bool {
        match self {
            Self::Armed {
                base: original,
                command: chosen,
                started_ms,
                owner,
                ..
            } => {
                let elapsed = now_ms - started_ms;
                original == base
                    && chosen == command
                    && elapsed.is_finite()
                    && (0. ..=super::super::COMMAND_MAX_PRESS_RELEASE_MS).contains(&elapsed)
                    && owner.as_ref().is_some_and(|owner| owner.is_current())
            }
            Self::Cancelled => false,
        }
    }
}

pub(super) fn arm_supply_gesture(
    gesture: &mut Signal<Option<SupplyGesture>>,
    base: &str,
    command: &str,
    next: SupplyGestureOrigin,
    shown: &OpenShown,
) -> bool {
    // A new physical gesture retires abandoned intent. Only the touchstart
    // companion of an active touch pointer preserves the first chosen command.
    if matches!(gesture.peek().as_ref(), Some(SupplyGesture::Armed { base: original, origin, .. })
        if original == base && origin.is_companion(next))
    {
        return false;
    }
    let now_ms = super::super::monotonic_now_ms();
    gesture.set(Some(SupplyGesture::Armed {
        base: base.into(),
        command: command.into(),
        started_ms: now_ms,
        origin: next,
        early: shown.too_early(base, command, now_ms),
        owner: super::super::recording_download::ExportOwner::capture_ordinary_selected(|| true)
            .ok(),
    }));
    true
}

pub(super) fn finish_supply_pointer(
    gesture: &mut Signal<Option<SupplyGesture>>,
    base: &str,
    id: i32,
    cancel: bool,
) {
    let owns = matches!(gesture.peek().as_ref(), Some(SupplyGesture::Armed { base: original, origin, owner, .. })
        if original == base && origin.owns_pointer(id) && owner.as_ref().is_some_and(|owner| owner.is_current()));
    if !owns {
        return;
    }
    if cancel {
        gesture.set(Some(SupplyGesture::Cancelled));
    } else if let Some(SupplyGesture::Armed { origin, .. }) = gesture.write().as_mut() {
        // Preserve the chosen click intent through a normal pointerup.
        origin.finish_pointer(id);
    }
}

pub(super) fn cancel_supply_gesture(gesture: &mut Signal<Option<SupplyGesture>>, base: &str) {
    // Blur from a previously focused valve must not cancel another valve's new press.
    let owned = matches!(gesture.peek().as_ref(), Some(SupplyGesture::Armed { base: original, .. }) if original == base);
    if owned {
        gesture.set(Some(SupplyGesture::Cancelled));
    }
}

/// Shows `text` in the button `base` for a while.
pub(super) fn show_notice(
    mut notice: Signal<(Option<(String, &'static str)>, u32)>,
    base: &str,
    text: &'static str,
) {
    let count = notice.peek().1.wrapping_add(1);
    notice.set((Some((base.into(), text)), count));
    spawn(async move {
        super::super::sleep_ms(CLOSED_NOTICE_MS).await;
        if notice.peek().1 == count {
            notice.set((None, count));
        }
    });
}
