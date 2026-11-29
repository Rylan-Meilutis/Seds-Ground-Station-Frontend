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
        ("Turbocharge", "Turbocharge"),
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
) -> bool {
    // A new physical gesture retires abandoned intent. Only the touchstart
    // companion of an active touch pointer preserves the first chosen command.
    if matches!(gesture.peek().as_ref(), Some(SupplyGesture::Armed { base: original, origin, .. })
        if original == base && origin.is_companion(next))
    {
        return false;
    }
    gesture.set(Some(SupplyGesture::Armed {
        base: base.into(),
        command: command.into(),
        started_ms: super::super::monotonic_now_ms(),
        origin: next,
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
