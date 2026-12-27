//! Native pointer, mouse, touch and key terminal events.
use super::*;

// Actual ActionsTab event handlers and Dioxus's supported desktop serialized
// metadata. Synthetic layout/policy are inputs; there is no native-device claim.
pub(super) fn native_terminal_actions() -> Element {
    use_context_provider(|| {
        Signal::new(dashboard::sequence_progress_host::StatusObservation::default())
    });
    let recording = use_signal(|| {
        serde_json::from_value::<dashboard::RecordingStatusMsg>(
            serde_json::json!({"mode":"idle","db_path":null}),
        )
        .unwrap()
    });
    let layout=serde_json::from_value::<dashboard::layout::ActionsTabLayout>(serde_json::json!({
        "show_fill_targets":false,"actions":[{"label":"Native terminal control","cmd":"Underglow","group":"Input control","border":"#fff","bg":"#000","fg":"#fff"},{"label":"Native Stop control","cmd":"Abort","group":"Input control","border":"#fff","bg":"#000","fg":"#fff"}]
    })).unwrap();
    rsx! {dashboard::ActionsTab{layout,action_policy:dashboard::ACTION_POLICY_SIGNAL.signal(),recording_status:recording,abort_only_mode:false,theme:dashboard::layout::ThemeConfig::default()}}
}

pub(super) async fn native_terminal_dom(
    server: &Server,
) -> (
    VirtualDom,
    dioxus::core::ElementId,
    dioxus::core::ElementId,
    tokio::sync::mpsc::UnboundedReceiver<QueuedCommand>,
) {
    let mut dom = VirtualDom::new(native_terminal_actions);
    setup(&dom, &server.base);
    policy(&dom, server, "terminal-1", true).await;
    let (tx, rx) = tokio::sync::mpsc::unbounded_channel();
    dom.in_scope(ScopeId::ROOT, || {
        *dashboard::WS_SENDER.write() = Some(dashboard::WsSender { tx });
    });
    let edits = dom.rebuild_to_vec();
    let id = |cmd: &str| {
        edits
            .edits
            .iter()
            .find_map(|edit| match edit {
                dioxus::core::Mutation::SetAttribute {
                    name: "data-dispatch-command",
                    value: dioxus::core::AttributeValue::Text(value),
                    id,
                    ..
                } if value == cmd => Some(*id),
                _ => None,
            })
            .expect("actual ActionsTab command button")
    };
    let (a, b) = (id("Underglow"), id("Abort"));
    dioxus::html::set_event_converter(Box::new(dioxus::html::SerializedHtmlEventConverter));
    (dom, a, b, rx)
}

pub(super) fn native_terminal_event(
    dom: &VirtualDom,
    id: dioxus::core::ElementId,
    name: &'static str,
    value: Box<dyn std::any::Any>,
) {
    let data = dioxus::html::PlatformEventData::new(value);
    dom.runtime().handle_event(
        name,
        Event::new(Rc::new(data) as Rc<dyn std::any::Any>, true),
        id,
    );
}

pub(super) fn native_terminal_mouse(button: i16) -> Box<dyn std::any::Any> {
    let mut value = serde_json::to_value(dioxus::html::SerializedMouseData::default()).unwrap();
    value["button"] = button.into();
    Box::new(serde_json::from_value::<dioxus::html::SerializedMouseData>(value).unwrap())
}

pub(super) fn native_terminal_pointer(
    id: i32,
    button: i16,
    primary: bool,
    touch: bool,
) -> Box<dyn std::any::Any> {
    let mut value = serde_json::to_value(dioxus::html::SerializedMouseData::default()).unwrap();
    let fields = serde_json::json!({"button":button,"pointer_id":id,"width":1.,"height":1.,"pressure":0.5,"tangential_pressure":0.,"tilt_x":0,"tilt_y":0,"twist":0,"pointer_type":if touch{"touch"}else{"mouse"},"is_primary":primary});
    value
        .as_object_mut()
        .unwrap()
        .extend(fields.as_object().unwrap().clone());
    Box::new(serde_json::from_value::<dioxus::html::SerializedPointerData>(value).unwrap())
}

pub(super) fn native_terminal_key(enter: bool, repeat: bool) -> Box<dyn std::any::Any> {
    use dioxus::html::input_data::keyboard_types::{Code, Location, Modifiers};
    Box::new(dioxus::html::SerializedKeyboardData::new(
        if enter {
            Key::Enter
        } else {
            Key::Character(" ".into())
        },
        if enter { Code::Enter } else { Code::Space },
        Location::Standard,
        repeat,
        Modifiers::empty(),
        false,
    ))
}

pub(super) fn native_terminal_touch(active: &[i32], changed: &[i32]) -> Box<dyn std::any::Any> {
    let points = |ids: &[i32]| {
        ids.iter().map(|id|serde_json::json!({"identifier":id,"client_x":0.,"client_y":0.,"page_x":0.,"page_y":0.,"screen_x":0.,"screen_y":0.,"force":0.5,"radius_x":1.,"radius_y":1.,"rotation_angle":0.})).collect::<Vec<_>>()
    };
    Box::new(serde_json::from_value::<dioxus::html::SerializedTouchData>(serde_json::json!({"alt_key":false,"ctrl_key":false,"meta_key":false,"shift_key":false,"touches":points(active),"changed_touches":points(changed),"target_touches":points(&active.iter().copied().filter(|id|changed.contains(id)).collect::<Vec<_>>())})).unwrap())
}

pub(super) fn native_terminal_wire(
    rx: &mut tokio::sync::mpsc::UnboundedReceiver<QueuedCommand>,
    cmd: &str,
    epoch: &str,
) {
    let row = rx
        .try_recv()
        .expect("explicit completed gesture must dispatch once");
    assert_eq!(
        serde_json::from_str::<serde_json::Value>(&row.wire).unwrap(),
        serde_json::json!({"cmd":cmd,"policy_epoch":epoch})
    );
    assert!(rx.try_recv().is_err());
}

#[tokio::test(flavor = "current_thread")]
async fn actual_native_pointer_click_waits_for_matching_current_pointer_up() {
    if !child(
        module_path!(),
        "actual_native_pointer_click_waits_for_matching_current_pointer_up",
    ) {
        return;
    }
    let server = Server::new();
    let (dom, a, _, mut rx) = native_terminal_dom(&server).await;
    native_terminal_event(
        &dom,
        a,
        "pointerdown",
        native_terminal_pointer(1, 0, true, false),
    );
    policy(&dom, &server, "terminal-2", true).await;
    native_terminal_event(
        &dom,
        a,
        "pointerdown",
        native_terminal_pointer(2, 0, true, false),
    );
    native_terminal_event(&dom, a, "click", native_terminal_mouse(0));
    assert!(
        rx.try_recv().is_err(),
        "NATIVE_OLD_CLICK_MUST_NOT_RELEASE_NEW_POINTER_BEFORE_UP"
    );
    native_terminal_event(
        &dom,
        a,
        "pointerup",
        native_terminal_pointer(1, 0, true, false),
    );
    native_terminal_event(&dom, a, "click", native_terminal_mouse(0));
    assert!(rx.try_recv().is_err());
    native_terminal_event(
        &dom,
        a,
        "pointerup",
        native_terminal_pointer(2, 2, true, false),
    );
    native_terminal_event(&dom, a, "click", native_terminal_mouse(0));
    assert!(rx.try_recv().is_err());
    native_terminal_event(
        &dom,
        a,
        "pointerup",
        native_terminal_pointer(2, 0, true, false),
    );
    native_terminal_event(&dom, a, "click", native_terminal_mouse(0));
    native_terminal_wire(&mut rx, "Underglow", "terminal-2");
    policy(&dom, &server, "terminal-3", true).await;
    native_terminal_event(
        &dom,
        a,
        "pointerdown",
        native_terminal_pointer(3, 0, true, false),
    );
    native_terminal_event(
        &dom,
        a,
        "pointercancel",
        native_terminal_pointer(3, -1, true, false),
    );
    native_terminal_event(
        &dom,
        a,
        "pointerup",
        native_terminal_pointer(3, 0, true, false),
    );
    native_terminal_event(&dom, a, "click", native_terminal_mouse(0));
    assert!(rx.try_recv().is_err());
    native_terminal_event(
        &dom,
        a,
        "pointerdown",
        native_terminal_pointer(4, 0, true, false),
    );
    native_terminal_event(
        &dom,
        a,
        "pointerup",
        native_terminal_pointer(4, 0, true, false),
    );
    native_terminal_event(&dom, a, "click", native_terminal_mouse(0));
    native_terminal_wire(&mut rx, "Underglow", "terminal-3");
}

#[tokio::test(flavor = "current_thread")]
async fn actual_native_mouse_and_right_pointer_use_actual_trigger_button() {
    if !child(
        module_path!(),
        "actual_native_mouse_and_right_pointer_use_actual_trigger_button",
    ) {
        return;
    }
    let server = Server::new();
    let (dom, a, _, mut rx) = native_terminal_dom(&server).await;
    native_terminal_event(
        &dom,
        a,
        "pointerdown",
        native_terminal_pointer(1, 2, true, false),
    );
    native_terminal_event(
        &dom,
        a,
        "pointerup",
        native_terminal_pointer(1, 2, true, false),
    );
    native_terminal_event(&dom, a, "click", native_terminal_mouse(2));
    assert!(
        rx.try_recv().is_err(),
        "NATIVE_RIGHT_BUTTON_IS_NOT_ORDINARY_PRIMARY_INTENT"
    );
    native_terminal_event(&dom, a, "mousedown", native_terminal_mouse(0));
    native_terminal_event(&dom, a, "click", native_terminal_mouse(0));
    assert!(rx.try_recv().is_err());
    native_terminal_event(&dom, a, "mouseup", native_terminal_mouse(2));
    native_terminal_event(&dom, a, "click", native_terminal_mouse(0));
    assert!(rx.try_recv().is_err());
    native_terminal_event(&dom, a, "mouseup", native_terminal_mouse(0));
    native_terminal_event(&dom, a, "click", native_terminal_mouse(0));
    native_terminal_wire(&mut rx, "Underglow", "terminal-1");
}

#[tokio::test(flavor = "current_thread")]
async fn actual_native_touch_identifier_and_secondary_stop_terminal_are_retained() {
    if !child(
        module_path!(),
        "actual_native_touch_identifier_and_secondary_stop_terminal_are_retained",
    ) {
        return;
    }
    let server = Server::new();
    let (dom, a, b, mut rx) = native_terminal_dom(&server).await;
    native_terminal_event(&dom, a, "touchstart", native_terminal_touch(&[11], &[11]));
    native_terminal_event(&dom, a, "click", native_terminal_mouse(0));
    assert!(
        rx.try_recv().is_err(),
        "NATIVE_TOUCH_REQUIRES_ORIGINAL_IDENTIFIER_TERMINAL"
    );
    native_terminal_event(&dom, a, "touchend", native_terminal_touch(&[11], &[12]));
    native_terminal_event(&dom, a, "click", native_terminal_mouse(0));
    assert!(rx.try_recv().is_err());
    native_terminal_event(&dom, a, "touchend", native_terminal_touch(&[], &[11]));
    native_terminal_event(&dom, a, "click", native_terminal_mouse(0));
    native_terminal_wire(&mut rx, "Underglow", "terminal-1");
    policy(&dom, &server, "terminal-2", true).await;
    native_terminal_event(&dom, a, "touchstart", native_terminal_touch(&[11], &[11]));
    native_terminal_event(
        &dom,
        b,
        "touchstart",
        native_terminal_touch(&[11, 22], &[22]),
    );
    native_terminal_event(&dom, a, "touchend", native_terminal_touch(&[22], &[11]));
    // The shell clicks ABORT while the finger is still down (0.5 s).
    native_terminal_event(&dom, b, "click", native_terminal_mouse(0));
    native_terminal_wire(&mut rx, "Abort", "terminal-2");
    // Another finger on an ordinary control does not hold back the next one.
    native_terminal_event(
        &dom,
        a,
        "touchstart",
        native_terminal_touch(&[11, 22], &[11]),
    );
    native_terminal_event(&dom, b, "touchend", native_terminal_touch(&[11], &[22]));
    native_terminal_event(&dom, b, "click", native_terminal_mouse(0));
    native_terminal_wire(&mut rx, "Abort", "terminal-2");
}

#[tokio::test(flavor = "current_thread")]
async fn actual_native_space_needs_key_up_but_enter_down_is_explicit() {
    if !child(
        module_path!(),
        "actual_native_space_needs_key_up_but_enter_down_is_explicit",
    ) {
        return;
    }
    let server = Server::new();
    let (dom, a, _, mut rx) = native_terminal_dom(&server).await;
    native_terminal_event(&dom, a, "keydown", native_terminal_key(false, false));
    native_terminal_event(&dom, a, "click", native_terminal_mouse(0));
    assert!(
        rx.try_recv().is_err(),
        "NATIVE_SPACE_INTENT_REQUIRES_ITS_KEY_UP"
    );
    native_terminal_event(&dom, a, "keyup", native_terminal_key(true, false));
    native_terminal_event(&dom, a, "click", native_terminal_mouse(0));
    assert!(rx.try_recv().is_err());
    native_terminal_event(&dom, a, "keyup", native_terminal_key(false, false));
    native_terminal_event(&dom, a, "click", native_terminal_mouse(0));
    native_terminal_wire(&mut rx, "Underglow", "terminal-1");
    policy(&dom, &server, "terminal-2", true).await;
    native_terminal_event(&dom, a, "keydown", native_terminal_key(true, false));
    native_terminal_event(&dom, a, "click", native_terminal_mouse(0));
    native_terminal_wire(&mut rx, "Underglow", "terminal-2");
    policy(&dom, &server, "terminal-3", true).await;
    native_terminal_event(&dom, a, "keydown", native_terminal_key(false, true));
    native_terminal_event(&dom, a, "keyup", native_terminal_key(false, true));
    native_terminal_event(&dom, a, "click", native_terminal_mouse(0));
    assert!(rx.try_recv().is_err());
    native_terminal_event(&dom, a, "keydown", native_terminal_key(false, false));
    native_terminal_event(&dom, a, "keyup", native_terminal_key(false, false));
    native_terminal_event(&dom, a, "click", native_terminal_mouse(0));
    native_terminal_wire(&mut rx, "Underglow", "terminal-3");
}

#[tokio::test(flavor = "current_thread")]
async fn actual_native_secondary_stop_cannot_be_consumed_by_unrelated_pointer_up() {
    if !child(
        module_path!(),
        "actual_native_secondary_stop_cannot_be_consumed_by_unrelated_pointer_up",
    ) {
        return;
    }
    let server = Server::new();
    let (dom, a, b, mut rx) = native_terminal_dom(&server).await;
    native_terminal_event(
        &dom,
        a,
        "pointerdown",
        native_terminal_pointer(11, 0, true, true),
    );
    policy(&dom, &server, "terminal-2", true).await;
    native_terminal_event(
        &dom,
        b,
        "pointerdown",
        native_terminal_pointer(22, 0, false, true),
    );
    native_terminal_event(
        &dom,
        a,
        "pointerup",
        native_terminal_pointer(11, 0, true, true),
    );
    assert!(rx.try_recv().is_err());
    // The shell clicks ABORT while the finger is still down (0.5 s).
    native_terminal_event(&dom, b, "click", native_terminal_mouse(0));
    native_terminal_wire(&mut rx, "Abort", "terminal-2");
    native_terminal_event(
        &dom,
        b,
        "pointerup",
        native_terminal_pointer(22, 0, false, true),
    );
    native_terminal_event(&dom, b, "click", native_terminal_mouse(0));
    native_terminal_wire(&mut rx, "Abort", "terminal-2");
}

/// Enter and Space on the focused button take the click's path, the station's
/// confirmation dialog included (Rylan, msg491): the key opens the dialog and
/// sends nothing; Cancel sends nothing; the dialog's button sends with the id.
#[tokio::test(flavor = "current_thread")]
async fn actual_native_focused_key_press_opens_the_station_confirmation_like_a_click() {
    if !child(
        module_path!(),
        "actual_native_focused_key_press_opens_the_station_confirmation_like_a_click",
    ) {
        return;
    }
    let server = Server::new();
    {
        let mut policy = server.fresh_policy.lock().unwrap();
        for control in policy["controls"].as_array_mut().unwrap() {
            if control["cmd"] == "Underglow" {
                control["confirm"] =
                    serde_json::json!({"id":"key_confirm","title":"t","message":"m","button":"b"});
            }
        }
    }
    let (dom, a, _, mut rx) = native_terminal_dom(&server).await;
    let pending = |dom: &VirtualDom| {
        dom.in_scope(
            ScopeId::ROOT,
            dashboard::command_confirmation::pending_command,
        )
    };
    // A click: the dialog, nothing sent; Cancel sends nothing.
    native_terminal_event(
        &dom,
        a,
        "pointerdown",
        native_terminal_pointer(1, 0, true, false),
    );
    native_terminal_event(
        &dom,
        a,
        "pointerup",
        native_terminal_pointer(1, 0, true, false),
    );
    native_terminal_event(&dom, a, "click", native_terminal_mouse(0));
    assert_eq!(
        pending(&dom).as_deref(),
        Some("Underglow"),
        "a click asks first"
    );
    assert!(rx.try_recv().is_err());
    dom.in_scope(
        ScopeId::ROOT,
        dashboard::command_confirmation::cancel_pending,
    );
    assert!(rx.try_recv().is_err(), "Cancel sends nothing");
    // Enter: the same dialog; Cancel sends nothing.
    policy(&dom, &server, "terminal-2", true).await;
    native_terminal_event(&dom, a, "keydown", native_terminal_key(true, false));
    native_terminal_event(&dom, a, "click", native_terminal_mouse(0));
    assert_eq!(
        pending(&dom).as_deref(),
        Some("Underglow"),
        "Enter asks first"
    );
    assert!(rx.try_recv().is_err(), "Enter never sends past the dialog");
    dom.in_scope(
        ScopeId::ROOT,
        dashboard::command_confirmation::cancel_pending,
    );
    assert!(rx.try_recv().is_err(), "Cancel sends nothing");
    // Space: the same dialog; its button sends once, with the station's id.
    policy(&dom, &server, "terminal-3", true).await;
    native_terminal_event(&dom, a, "keydown", native_terminal_key(false, false));
    native_terminal_event(&dom, a, "keyup", native_terminal_key(false, false));
    native_terminal_event(&dom, a, "click", native_terminal_mouse(0));
    assert_eq!(
        pending(&dom).as_deref(),
        Some("Underglow"),
        "Space asks first"
    );
    assert!(rx.try_recv().is_err());
    dom.in_scope(
        ScopeId::ROOT,
        dashboard::command_confirmation::confirm_pending,
    );
    let row = rx.try_recv().expect("the confirmed key press is sent");
    assert_eq!(
        serde_json::from_str::<serde_json::Value>(&row.wire).unwrap(),
        serde_json::json!({"cmd":"Underglow","policy_epoch":"terminal-3","confirm":"key_confirm"})
    );
    assert!(rx.try_recv().is_err());
}
