//! Command presses, confirmation and feedback for dashboard buttons.
use super::*;

pub(in crate::telemetry_dashboard) fn send_confirmed_cmd(cmd: &str, owner: CommandOwner) {
    if owner.command() != cmd || !owner.is_current() {
        return;
    }
    if !action_policy_control_enabled(&ACTION_POLICY_SIGNAL.read(), cmd)
        || !auth::can_send_command(cmd)
    {
        let reason = if !auth::can_send_command(cmd) {
            "Your account is not permitted to send this command.".to_string()
        } else {
            ACTION_POLICY_SIGNAL.read().controls.iter().find(|control| control.cmd == cmd)
                .and_then(|control| control.disabled_reason.clone())
                .unwrap_or_else(|| "GroundStation currently marks this command unavailable. Review unavailable controls for details.".into())
        };
        *COMMAND_SEND_ERROR.write() = Some(format!("{cmd}: {reason}"));
        log!("[CMD] blocked cmd='{cmd}'");
        return;
    }
    if auth::command_uses_primary_proxy(&auth::current_status(), cmd) {
        send_primary_request(cmd, owner);
        return;
    }
    let sender = WS_SENDER.read().clone();
    match sender.map_or_else(
        || Err("disconnected".into()),
        |sender| sender.send_owned(owner),
    ) {
        Ok(()) => {
            *COMMAND_SEND_ERROR.write() = None;
            log!("[CMD] dispatched cmd='{cmd}'");
            // After the send: shows the HITL valve warning, changes nothing.
            hitl_launch_notice::note_sent(&ACTION_POLICY_SIGNAL.peek(), cmd);
            schedule_action_policy_resync();
        }
        Err(error) => {
            log!("[CMD] send failed for '{cmd}': {error}");
            *COMMAND_SEND_ERROR.write() = Some(format!("Command not sent: {error}"));
            clear_command_feedback_latches();
        }
    }
}

pub(in crate::telemetry_dashboard) fn schedule_action_policy_resync() {
    let mut epoch = ACTION_POLICY_RESYNC_EPOCH.write();
    *epoch = epoch.wrapping_add(1);
}

pub(in crate::telemetry_dashboard) fn clear_command_feedback_latches() {
    // Policy refresh, dialog cancellation and old response feedback must not
    // erase a physical gesture's original owner. A release consumes the retained
    // tombstone; only an explicit new down may replace it.
    if let Ok(mut last) = LAST_COMMAND_ACTIVATION.lock() {
        last.take();
    }
}

pub(in crate::telemetry_dashboard) fn should_send_command_activation(
    cmd: &str,
    owner: &CommandOwner,
) -> bool {
    let now = monotonic_now_ms();
    let Ok(mut last) = LAST_COMMAND_ACTIVATION.lock() else {
        return false;
    };
    if let Some((original, last_ts)) = last.as_ref()
        && original.command() == cmd
        && original.epoch() == owner.epoch()
        && original.is_current()
        && now - *last_ts <= COMMAND_ACTIVATION_DEDUP_MS
    {
        return false;
    }
    *last = Some((owner.clone(), now));
    true
}

// These input boundaries run synchronously in the owning UI runtime. The
// native socket task carries their Send owner unchanged and checks it again.
pub(in crate::telemetry_dashboard) fn record_command_press(
    source: &str,
    cmd: &str,
    origin: command_owner::PressOrigin,
    primary: bool,
    proxy: bool,
    terminal_seen: bool,
) {
    use command_owner::PressOrigin;
    if origin == PressOrigin::Keyboard {
        let Ok(mut sources) = COMMAND_KEYBOARD_SOURCES.lock() else {
            return;
        };
        sources.remember(source);
    }
    let Ok(pending) = PENDING_COMMAND_PRESS.lock() else {
        return;
    };
    let companion = pending.as_ref().is_some_and(|old| match origin {
        // A mouse event following any pointer/touch is compatibility, even if
        // its owner retired or a release already consumed that gesture.
        PressOrigin::Mouse { .. } => matches!(
            old.origin,
            PressOrigin::Pointer { .. } | PressOrigin::Touch { .. }
        ),
        PressOrigin::Touch { .. } => {
            old.source == source && matches!(old.origin, PressOrigin::Pointer { touch: true, .. })
        }
        _ => false,
    });
    drop(pending);
    if companion {
        return;
    }
    let owner = CommandOwner::capture(cmd).ok();
    if !primary && !owner.as_ref().is_some_and(CommandOwner::is_emergency) {
        return;
    }
    // On the RRLS every ordinary button follows the primary's mirrored action
    // policy and is sent through the primary, which checks it again.
    let via_primary = auth::command_uses_primary_proxy(&auth::current_status(), cmd);
    let allowed = auth::can_send_command(cmd)
        && if proxy {
            via_primary
        } else {
            action_policy_control_enabled(&ACTION_POLICY_SIGNAL.read(), cmd)
        };
    let proxy = proxy || via_primary;
    let Ok(mut pending) = PENDING_COMMAND_PRESS.lock() else {
        return;
    };
    *pending = Some(command_owner::PendingCommandPress {
        source: source.into(),
        command: cmd.into(),
        started_ms: monotonic_now_ms(),
        owner: owner.filter(|_| allowed),
        origin,
        proxy,
        consumed: false,
        terminal_seen,
    });
}

#[cfg(all(test, not(target_arch = "wasm32")))]
pub(crate) fn command_pointer_down(
    source: &str,
    cmd: &str,
    id: i32,
    touch: bool,
    is_primary: bool,
    proxy: bool,
) {
    record_command_press(
        source,
        cmd,
        command_owner::PressOrigin::Pointer {
            id,
            touch,
            button: Some(dioxus::html::input_data::MouseButton::Primary),
        },
        is_primary,
        proxy,
        false,
    );
}

#[cfg(all(test, not(target_arch = "wasm32")))]
pub(crate) fn command_touch_start(source: &str, cmd: &str, single_touch: bool, proxy: bool) {
    record_command_press(
        source,
        cmd,
        command_owner::PressOrigin::Touch { id: 0 },
        single_touch,
        proxy,
        false,
    );
}

#[cfg(all(test, not(target_arch = "wasm32")))]
pub(crate) fn command_mouse_down(source: &str, cmd: &str, proxy: bool) {
    record_command_press(
        source,
        cmd,
        command_owner::PressOrigin::Mouse {
            button: dioxus::html::input_data::MouseButton::Primary,
        },
        true,
        proxy,
        false,
    );
}

#[cfg(all(test, not(target_arch = "wasm32")))]
pub(crate) fn command_key_down(source: &str, cmd: &str, proxy: bool) {
    record_command_press(
        source,
        cmd,
        command_owner::PressOrigin::Keyboard,
        true,
        proxy,
        true,
    );
}

// Terminal events never mint or refresh authority. They can only complete or
// cancel the retained source/origin/ID selected by an earlier genuine down.
pub(in crate::telemetry_dashboard) fn command_terminal(
    source: &str,
    matches: impl FnOnce(command_owner::PressOrigin) -> bool,
    canceled: bool,
) {
    let Ok(mut pending) = PENDING_COMMAND_PRESS.lock() else {
        return;
    };
    let Some(pending) = pending.as_mut() else {
        return;
    };
    if pending.source != source || pending.consumed || !matches(pending.origin) {
        return;
    }
    if canceled {
        pending.consumed = true;
    } else {
        pending.terminal_seen = true;
    }
}

pub(crate) fn command_pointer_down_event(
    source: &str,
    cmd: &str,
    event: &PointerEvent,
    proxy: bool,
) {
    let touch = event.pointer_type() == "touch";
    let button = event.trigger_button();
    let eligible = event.is_primary()
        && (touch || button == Some(dioxus::html::input_data::MouseButton::Primary));
    record_command_press(
        source,
        cmd,
        command_owner::PressOrigin::Pointer {
            id: event.pointer_id(),
            touch,
            button,
        },
        eligible,
        proxy,
        false,
    );
}

pub(crate) fn command_pointer_up_event(source: &str, event: &PointerEvent) {
    command_terminal(
        source,
        |origin| matches!(origin,command_owner::PressOrigin::Pointer{id,touch,button} if id==event.pointer_id()&&(touch||button==event.trigger_button())),
        false,
    );
}

pub(crate) fn command_pointer_cancel_event(source: &str, event: &PointerEvent) {
    command_terminal(
        source,
        |origin| matches!(origin,command_owner::PressOrigin::Pointer{id,..} if id==event.pointer_id()),
        true,
    );
}

pub(crate) fn command_mouse_down_event(source: &str, cmd: &str, event: &MouseEvent, proxy: bool) {
    let Some(button) = event.trigger_button() else {
        return;
    };
    record_command_press(
        source,
        cmd,
        command_owner::PressOrigin::Mouse { button },
        button == dioxus::html::input_data::MouseButton::Primary,
        proxy,
        false,
    );
}

pub(crate) fn command_mouse_up_event(source: &str, event: &MouseEvent) {
    let Some(button) = event.trigger_button() else {
        return;
    };
    command_terminal(
        source,
        |origin| matches!(origin,command_owner::PressOrigin::Mouse{button:owned} if owned==button),
        false,
    );
}

pub(crate) fn command_key_down_event(source: &str, cmd: &str, event: &KeyboardEvent, proxy: bool) {
    let key = event.key();
    if !event.is_auto_repeating() && (key == Key::Enter || key.to_string() == " ") {
        record_command_press(
            source,
            cmd,
            command_owner::PressOrigin::Keyboard,
            true,
            proxy,
            key == Key::Enter,
        );
    }
}

pub(crate) fn command_key_up_event(source: &str, event: &KeyboardEvent) {
    if event.key().to_string() == " " {
        command_terminal(
            source,
            |origin| origin == command_owner::PressOrigin::Keyboard,
            false,
        );
    }
}

pub(in crate::telemetry_dashboard) struct CommandTouches {
    pub(in crate::telemetry_dashboard) active: Vec<i32>,
    pub(in crate::telemetry_dashboard) changed: Vec<i32>,
}

pub(in crate::telemetry_dashboard) fn command_touches(
    event: &TouchEvent,
) -> Option<CommandTouches> {
    let data = event.data();
    #[cfg(target_arch = "wasm32")]
    let lists = {
        let raw = data.downcast::<web_sys::TouchEvent>()?;
        let ids = |list: web_sys::TouchList| -> Option<Vec<i32>> {
            if list.length() > 16 {
                return None;
            }
            (0..list.length())
                .map(|i| list.item(i).map(|point| point.identifier()))
                .collect()
        };
        (ids(raw.touches())?, ids(raw.changed_touches())?)
    };
    #[cfg(not(target_arch = "wasm32"))]
    let lists = {
        if data.touches().len() > 16
            || data.touches_changed().len() > 16
            || data.target_touches().len() > 16
        {
            return None;
        }
        // Desktop's public TouchPoint hides identifier(), but its actual
        // supported serialization preserves the real i32 ID. Never invent one.
        let value = serde_json::to_value(data.as_ref()).ok()?;
        let ids = |field: &str| -> Option<Vec<i32>> {
            let values = value.get(field)?.as_array()?;
            if values.len() > 16 {
                return None;
            }
            values
                .iter()
                .map(|point| i32::try_from(point.get("identifier")?.as_i64()?).ok())
                .collect()
        };
        (ids("touches")?, ids("changed_touches")?)
    };
    if lists
        .0
        .iter()
        .collect::<std::collections::BTreeSet<_>>()
        .len()
        != lists.0.len()
        || lists
            .1
            .iter()
            .collect::<std::collections::BTreeSet<_>>()
            .len()
            != lists.1.len()
    {
        return None;
    }
    Some(CommandTouches {
        active: lists.0,
        changed: lists.1,
    })
}

pub(crate) fn command_touch_start_event(source: &str, cmd: &str, event: &TouchEvent, proxy: bool) {
    let Some(touches) = command_touches(event) else {
        return;
    };
    let [id] = touches.changed.as_slice() else {
        return;
    };
    if !touches.active.contains(id) {
        return;
    }
    record_command_press(
        source,
        cmd,
        command_owner::PressOrigin::Touch { id: *id },
        touches.active.len() == 1,
        proxy,
        false,
    );
}

pub(crate) fn command_touch_end_event(source: &str, event: &TouchEvent) {
    let Some(touches) = command_touches(event) else {
        return;
    };
    command_terminal(
        source,
        |origin| matches!(origin,command_owner::PressOrigin::Touch{id} if touches.changed.contains(&id)&&!touches.active.contains(&id)),
        false,
    );
}

pub(crate) fn command_touch_cancel_event(source: &str, event: &TouchEvent) {
    let Some(touches) = command_touches(event) else {
        return;
    };
    command_terminal(
        source,
        |origin| matches!(origin,command_owner::PressOrigin::Touch{id} if touches.changed.contains(&id)),
        true,
    );
}

pub(in crate::telemetry_dashboard) fn release_command_press(source: &str) {
    let captured = {
        let Ok(mut slot) = PENDING_COMMAND_PRESS.lock() else {
            return;
        };
        let Some(pending) = slot.as_mut() else {
            return;
        };
        // A late release from another control cannot consume a newer Stop.
        if pending.source != source || pending.consumed {
            return;
        }
        pending.consumed = true;
        pending.clone()
    };
    let elapsed = monotonic_now_ms() - captured.started_ms;
    let Some(owner) = captured.owner else {
        return;
    };
    if !elapsed.is_finite()
        || !(0. ..=COMMAND_MAX_PRESS_RELEASE_MS).contains(&elapsed)
        || !owner.is_current()
        || !auth::can_send_command(&captured.command)
        || (!captured.proxy
            && !action_policy_control_enabled(&ACTION_POLICY_SIGNAL.read(), &captured.command))
        || !should_send_command_activation(&captured.command, &owner)
    {
        return;
    }
    let dispatch: fn(&str, CommandOwner) = if captured.proxy {
        send_primary_request
    } else {
        send_confirmed_cmd
    };
    command_confirmation::request(&captured.command, owner, dispatch);
}

/// The press that this button still holds: when it began, and whether with a
/// key. None for a touch: its click goes to the button that is under the finger
/// on release, wherever that card stood before (`actions_tab::places`).
pub(in crate::telemetry_dashboard) fn held_press(source: &str) -> Option<(f64, bool)> {
    use command_owner::PressOrigin;
    PENDING_COMMAND_PRESS
        .lock()
        .ok()?
        .as_ref()
        .filter(|press| press.source == source && !press.consumed)
        .filter(|press| {
            !matches!(
                press.origin,
                PressOrigin::Touch { .. } | PressOrigin::Pointer { touch: true, .. }
            )
        })
        .map(|press| (press.started_ms, press.origin == PressOrigin::Keyboard))
}

pub(crate) fn command_click(source: &str, cmd: &str, event: &MouseEvent, proxy: bool) {
    #[cfg(target_arch = "wasm32")]
    let (origin, released_pointer) = {
        use wasm_bindgen::JsCast;
        let data = event.data();
        let raw = data.downcast::<web_sys::MouseEvent>();
        let origin = command_owner::ClickOrigin::from_mouse_detail(raw.map(|raw| raw.detail()));
        (
            origin,
            raw.and_then(|raw| raw.dyn_ref::<web_sys::PointerEvent>())
                .map(|pointer| pointer.pointer_id()),
        )
    };
    #[cfg(not(target_arch = "wasm32"))]
    let (origin, released_pointer) = {
        let _ = event;
        (command_owner::ClickOrigin::from_mouse_detail(None), None)
    };
    command_click_with_origin(source, cmd, origin, released_pointer, proxy);
}

// This normalized event adapter is also exercised by native control tests. It
// does not confer permission; the original CommandOwner and server do that.
pub(in crate::telemetry_dashboard) fn command_click_with_origin(
    source: &str,
    cmd: &str,
    origin: command_owner::ClickOrigin,
    released_pointer: Option<i32>,
    proxy: bool,
) {
    use command_owner::{ClickOrigin, PressOrigin};
    if cmd == abort_press::COMMAND {
        abort_press::press();
        return;
    }
    let blocked = COMMAND_KEYBOARD_SOURCES
        .lock()
        .map_or(true, |sources| sources.blocks_uncorrelated(source));
    let Ok(pending) = PENDING_COMMAND_PRESS.lock() else {
        return;
    };
    if pending.as_ref().is_some_and(|old| {
        old.source == source
            && !old.consumed
            && origin == ClickOrigin::Unknown
            && !old.terminal_seen
    }) {
        return;
    }
    if pending.as_ref().is_some_and(|old| old.source == source && !old.consumed && match origin {
        ClickOrigin::KeyboardOrAccessible => matches!(old.origin, PressOrigin::Pointer { .. } | PressOrigin::Touch { .. } | PressOrigin::Mouse { .. }),
        ClickOrigin::Pointer => matches!(old.origin, PressOrigin::Keyboard | PressOrigin::Accessible)
            || matches!(old.origin, PressOrigin::Pointer { id, .. } if released_pointer.is_some_and(|released| released != id)),
        ClickOrigin::Unknown => false,
    }) { return; }
    // An old keyboard source never becomes a fresh click-only owner after its
    // pending record was replaced. Unknown/overflow is fail closed for this
    // fallback only; genuine down events and Emergency remain available.
    let can_activate = !blocked
        && pending
            .as_ref()
            .is_none_or(|old| old.consumed && old.origin != PressOrigin::Keyboard);
    let legacy_click = !blocked
        && !station_policy_context::epoch_fencing_required()
        && pending
            .as_ref()
            .is_none_or(|old| old.consumed && old.origin == PressOrigin::Accessible);
    drop(pending);
    if (origin == ClickOrigin::KeyboardOrAccessible && can_activate) || legacy_click {
        record_command_press(source, cmd, PressOrigin::Accessible, true, proxy, true);
    }
    release_command_press(source);
}

#[cfg(all(test, not(target_arch = "wasm32")))]
pub(crate) fn send_cmd_from_press(cmd: &str) {
    command_key_down(cmd, cmd, false);
}

#[cfg(all(test, not(target_arch = "wasm32")))]
pub(crate) fn send_cmd_from_click(cmd: &str) {
    release_command_press(cmd);
}

pub(crate) fn command_feedback_active(cmd: &str) -> bool {
    let now = monotonic_now_ms();
    let pending_active = PENDING_COMMAND_PRESS.lock().ok().is_some_and(|pending| {
        pending.as_ref().is_some_and(|press| {
            press.command == cmd
                && !press.consumed
                && now - press.started_ms <= COMMAND_MAX_PRESS_RELEASE_MS
                && press.owner.as_ref().is_some_and(CommandOwner::is_current)
        })
    });
    pending_active
        || LAST_COMMAND_ACTIVATION
            .lock()
            .ok()
            .and_then(|last| last.clone())
            .is_some_and(|(original, last_ts)| {
                original.command() == cmd
                    && original.is_current()
                    && now - last_ts <= COMMAND_VISUAL_FEEDBACK_MS
            })
}
