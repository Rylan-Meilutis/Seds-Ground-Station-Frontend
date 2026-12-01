//! The shared numeric field ([`NumberWithUnit`]), built on
//! [`super::numeric_draft`]. Kept free of other dashboard modules so the
//! standalone previews (`examples/`) can include it as it is.
use super::numeric_draft::{NumberFormErrors, NumberRule, validate};
use dioxus::prelude::*;

/// The shared numeric field: what the user types is kept as typed (a draft),
/// so the field can be emptied and retyped; it is checked against
/// `min`/`max`/`step` (see [`super::numeric_draft`]) on blur and Enter, never
/// snapped back while typing. With a `label` it is the settings look: the
/// label above, the unit beside the field ("20 min") and never wrapped away.
/// Without one it is the bare field (with the unit beside it if given), for a
/// caller's own `label`.
///
/// Two ways to use it:
/// - `oncommit`: the field owns the draft and calls back with the parsed
///   value (`None`: an `optional` field left empty) on blur or Enter when it
///   is valid and changed. An invalid draft stays on screen with its message
///   and is not committed; a new `value` from outside is shown only while the
///   field is neither focused nor holding an unusable draft.
/// - `oninput` only: the caller keeps the draft string (a form with Save) and
///   checks it on Save; the field still follows the caller's `value` only
///   while not focused.
///
/// `form` collects the field's message while its draft is unusable, for a
/// Save button to be disabled with the reason ([`super::numeric_draft::form_problem`]).
#[component]
pub(crate) fn NumberWithUnit(
    #[props(default)] label: String,
    #[props(default)] aria_label: Option<String>,
    /// Element id, for a `label for` outside the control.
    #[props(default)]
    id: Option<String>,
    #[props(default)] unit: String,
    /// The current value as text (the caller's draft, or the stored value).
    value: String,
    #[props(default)] disabled: bool,
    /// Marks the value as refused (`aria-invalid`).
    #[props(default)]
    invalid: bool,
    #[props(default)] min: Option<String>,
    #[props(default)] max: Option<String>,
    #[props(default)] step: Option<String>,
    /// Whole numbers only (`step` is only the browser's hint).
    #[props(default)]
    integer: bool,
    /// Empty is allowed and means "unset"/default; otherwise empty is "Required".
    #[props(default)]
    optional: bool,
    #[props(default)] hint: Option<String>,
    #[props(default)] placeholder: Option<String>,
    /// Inline style for the input itself (fields outside Settings).
    #[props(default)]
    input_style: Option<String>,
    /// The caller's message for this field, shown in place of the field's own.
    #[props(default)]
    error: Option<String>,
    /// The caller shows the validation message itself.
    #[props(default)]
    quiet: bool,
    #[props(default)] form: Option<Signal<NumberFormErrors>>,
    /// `data-field` value for tests and form code.
    #[props(default)]
    data_field: Option<String>,
    /// Changing this drops the field's draft (a form's Discard).
    #[props(default)]
    reset: u64,
    #[props(default)] oninput: Option<EventHandler<String>>,
    #[props(default)] oncommit: Option<EventHandler<Option<f64>>>,
) -> Element {
    let rule = NumberRule::from_attributes(min.as_deref(), max.as_deref(), integer, optional);
    let mut draft = use_signal(|| None::<String>);
    let mut touched = use_signal(|| false);
    // Typed in since focus or the last commit: leaving an untouched field
    // checks nothing (an empty form field is not "Required" until used).
    let mut edited = use_signal(|| false);
    let mut seen_reset = use_signal(|| reset);
    if *seen_reset.peek() != reset {
        seen_reset.set(reset);
        draft.set(None);
        edited.set(false);
        touched.set(false);
    }
    // Named explicitly: a label around the field would add its value to the name.
    let base = aria_label.clone().unwrap_or_else(|| label.clone());
    let name = if base.is_empty() || unit.is_empty() {
        base.clone()
    } else {
        format!("{base} ({unit})")
    };
    let form_key = if base.is_empty() {
        id.clone().unwrap_or_else(|| "Value".into())
    } else {
        base.clone()
    };
    {
        let key = form_key.clone();
        use_drop(move || {
            if let Some(mut form) = form
                && form.peek().contains_key(&key)
            {
                form.write().remove(&key);
            }
        });
    }
    let report = {
        let key = form_key.clone();
        move |problem: Option<String>| {
            let Some(mut form) = form else { return };
            let current = form.peek().get(&key).cloned();
            if current != problem {
                match problem {
                    Some(message) => form.write().insert(key.clone(), message),
                    None => form.write().remove(&key),
                };
            }
        }
    };
    // Nothing unusable on screen (after a reset, say): nothing to report.
    if draft.peek().is_none() && !*touched.peek() {
        if let Some(mut form) = form
            && form.peek().contains_key(&form_key)
        {
            form.write().remove(&form_key);
        }
    }
    let shown = draft.read().clone().unwrap_or_else(|| value.clone());
    let own_problem = if *touched.read() {
        validate(&shown, &rule).err()
    } else {
        None
    };
    let message = error
        .clone()
        .or(if quiet { None } else { own_problem.clone() });
    let is_invalid = invalid || error.is_some() || own_problem.is_some();
    let owns_draft = oncommit.is_some();
    let report_input = report.clone();
    let commit = {
        let rule = rule.clone();
        let value = value.clone();
        move |leaving: bool| {
            if !*edited.peek() {
                if leaving {
                    draft.set(None);
                }
                return;
            }
            let text = draft.peek().clone().unwrap_or_else(|| value.clone());
            match validate(&text, &rule) {
                Ok(parsed) => {
                    edited.set(false);
                    touched.set(false);
                    report(None);
                    if let Some(oncommit) = oncommit {
                        let before = validate(&value, &rule).ok().flatten();
                        if parsed != before {
                            oncommit.call(parsed);
                        }
                    }
                    if leaving {
                        draft.set(None);
                    }
                }
                Err(problem) => {
                    touched.set(true);
                    report(Some(problem));
                    // A caller-owned draft is the caller's to keep.
                    if leaving && !owns_draft {
                        draft.set(None);
                    }
                }
            }
        }
    };
    let mut on_blur = commit.clone();
    let mut on_enter = commit;
    let input_rule = rule.clone();
    let field = rsx! {
        input {
            id: id.clone(),
            r#type: "text",
            inputmode: rule.inputmode(),
            autocomplete: "off",
            spellcheck: "false",
            "aria-label": (!name.is_empty()).then(|| name.clone()),
            "aria-invalid": if is_invalid { "true" } else { "false" },
            "data-field": data_field.clone(),
            "data-number-field": "",
            disabled,
            min: min.clone(),
            max: max.clone(),
            step: step.clone(),
            placeholder: placeholder.clone(),
            style: input_style.clone(),
            value: "{shown}",
            onfocus: {
                let value = value.clone();
                move |_| {
                    if draft.peek().is_none() {
                        draft.set(Some(value.clone()));
                    }
                }
            },
            oninput: move |event| {
                let raw = event.value();
                draft.set(Some(raw.clone()));
                edited.set(true);
                if *touched.peek() || form.is_some() {
                    report_input(validate(&raw, &input_rule).err());
                }
                if let Some(oninput) = oninput {
                    oninput.call(raw);
                }
            },
            onblur: move |_| on_blur(true),
            onkeydown: move |event| {
                if event.key() == Key::Enter {
                    on_enter(false);
                }
            },
        }
    };
    let field = if unit.is_empty() {
        field
    } else {
        rsx! {
            span { class: "gs26-number-unit",
                {field}
                span { class: "gs26-number-unit-suffix", "aria-hidden": "true", "{unit}" }
            }
        }
    };
    let problem = message.map(|text| {
        rsx! {
            span { role: "alert", class: "gs26-number-error", "data-number-error": "",
                style: "display:block;margin:0;font-size:12px;line-height:1.4;color:var(--gs26-error-text,#f87171);",
                "{text}"
            }
        }
    });
    rsx! {
        if label.is_empty() {
            {field}
            {problem}
        } else {
            label { class: "gs26-setting-field",
                span { "{label}" }
                {field}
                {problem}
            }
        }
        if let Some(hint) = hint {
            p { class: "gs26-setting-hint", "{hint}" }
        }
    }
}
