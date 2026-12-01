//! Numeric fields: the text being typed, checked only when it is used.
//!
//! A numeric field holds what the user types (a draft string). Any text is
//! allowed while editing, so a field can be emptied and retyped and a value
//! can pass through "", "-", "." or "1." on its way. The draft is parsed and
//! checked against its [`NumberRule`] on blur, Enter or Save; nothing is
//! written before that. [`super::form_controls::NumberWithUnit`] is the shared
//! control built on this.
use std::collections::BTreeMap;

/// What a numeric field accepts.
#[derive(Clone, Debug, Default, PartialEq)]
pub(crate) struct NumberRule {
    pub min: Option<f64>,
    pub max: Option<f64>,
    /// Whole numbers only.
    pub integer: bool,
    /// Empty means "unset" (the model's default) instead of "Required".
    pub optional: bool,
}

impl NumberRule {
    /// The rule a field's `min`/`max` attributes describe. `step` is only a
    /// hint for the browser; whole numbers are asked for with `integer`.
    pub(crate) fn from_attributes(
        min: Option<&str>,
        max: Option<&str>,
        integer: bool,
        optional: bool,
    ) -> Self {
        let attr = |text: Option<&str>| text.and_then(parse_number);
        Self {
            min: attr(min),
            max: attr(max),
            integer,
            optional,
        }
    }

    /// The on-screen keyboard: digits only, a decimal pad, or the text
    /// keyboard when a minus sign is needed (phone decimal pads lack one).
    pub(crate) fn inputmode(&self) -> &'static str {
        match self.min {
            Some(min) if min >= 0.0 && self.integer => "numeric",
            Some(min) if min >= 0.0 => "decimal",
            _ => "text",
        }
    }
}

/// `text` as a number: trimmed, a lone `,` read as the decimal point, finite.
pub(crate) fn parse_number(text: &str) -> Option<f64> {
    let text = text.trim();
    let normalized;
    let text = if !text.contains('.') && text.matches(',').count() == 1 {
        normalized = text.replace(',', ".");
        normalized.as_str()
    } else {
        text
    };
    text.parse::<f64>().ok().filter(|value| value.is_finite())
}

/// A number as typed into a field: no trailing ".0".
pub(crate) fn format_number(value: f64) -> String {
    let text = format!("{value}");
    text.strip_suffix(".0").map(str::to_owned).unwrap_or(text)
}

/// The draft checked against `rule`: `Ok(None)` is an empty optional field,
/// `Ok(Some(v))` a usable value, `Err` the message shown under the field.
pub(crate) fn validate(text: &str, rule: &NumberRule) -> Result<Option<f64>, String> {
    if text.trim().is_empty() {
        return if rule.optional {
            Ok(None)
        } else {
            Err("Required".into())
        };
    }
    let Some(value) = parse_number(text) else {
        return Err("Enter a number".into());
    };
    if rule.integer && value.fract() != 0.0 {
        return Err("Enter a whole number".into());
    }
    let below = rule.min.is_some_and(|min| value < min);
    let above = rule.max.is_some_and(|max| value > max);
    if below || above {
        return Err(match (rule.min, rule.max) {
            (Some(min), Some(max)) => {
                format!("Enter {} to {}", format_number(min), format_number(max))
            }
            (Some(min), None) => format!("Enter {} or more", format_number(min)),
            (None, Some(max)) => format!("Enter {} or less", format_number(max)),
            (None, None) => unreachable!("out of range needs a bound"),
        });
    }
    Ok(Some(value))
}

/// The fields of one form whose drafts cannot be used yet: field name →
/// message. A form's Save is disabled while this is non-empty.
pub(crate) type NumberFormErrors = BTreeMap<String, String>;

/// Why a form cannot be saved: its first unusable field.
pub(crate) fn form_problem(errors: &NumberFormErrors) -> Option<String> {
    errors
        .iter()
        .next()
        .map(|(name, message)| format!("{name}: {message}"))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn rule(min: Option<f64>, max: Option<f64>) -> NumberRule {
        NumberRule {
            min,
            max,
            ..NumberRule::default()
        }
    }

    #[test]
    fn an_empty_required_field_is_required_and_an_optional_one_is_unset() {
        let required = rule(Some(0.0), Some(10.0));
        assert_eq!(validate("", &required), Err("Required".into()));
        assert_eq!(validate("   ", &required), Err("Required".into()));
        let optional = NumberRule {
            optional: true,
            ..required
        };
        assert_eq!(validate("", &optional), Ok(None));
        assert_eq!(validate("4", &optional), Ok(Some(4.0)));
    }

    #[test]
    fn partial_text_while_typing_is_not_a_number_yet() {
        let any = rule(None, None);
        for partial in ["-", ".", "-.", "1e", "1e-", "abc"] {
            assert_eq!(
                validate(partial, &any),
                Err("Enter a number".into()),
                "{partial}"
            );
        }
        // Rust and the field agree that "1." is one.
        assert_eq!(validate("1.", &any), Ok(Some(1.0)));
        assert_eq!(validate("-2.5", &any), Ok(Some(-2.5)));
        assert_eq!(validate(" 7 ", &any), Ok(Some(7.0)));
        assert_eq!(validate("NaN", &any), Err("Enter a number".into()));
        assert_eq!(validate("inf", &any), Err("Enter a number".into()));
    }

    #[test]
    fn a_decimal_comma_is_read_as_a_point() {
        assert_eq!(parse_number("43,5"), Some(43.5));
        assert_eq!(parse_number("1,000.5"), None);
    }

    #[test]
    fn range_and_whole_number_messages() {
        assert_eq!(
            validate("4", &rule(Some(5.0), Some(60.0))),
            Err("Enter 5 to 60".into())
        );
        assert_eq!(
            validate("61", &rule(Some(5.0), Some(60.0))),
            Err("Enter 5 to 60".into())
        );
        assert_eq!(validate("5", &rule(Some(5.0), Some(60.0))), Ok(Some(5.0)));
        assert_eq!(
            validate("-1", &rule(Some(0.0), None)),
            Err("Enter 0 or more".into())
        );
        assert_eq!(
            validate("2.5", &rule(None, Some(2.0))),
            Err("Enter 2 or less".into())
        );
        let whole = NumberRule {
            integer: true,
            ..rule(Some(1.0), None)
        };
        assert_eq!(validate("2.5", &whole), Err("Enter a whole number".into()));
        assert_eq!(validate("3", &whole), Ok(Some(3.0)));
    }

    #[test]
    fn attributes_describe_the_rule() {
        let minutes = NumberRule::from_attributes(Some("5"), Some("60"), true, false);
        assert_eq!(
            (minutes.min, minutes.max, minutes.integer),
            (Some(5.0), Some(60.0), true)
        );
        assert_eq!(minutes.inputmode(), "numeric");
        let volts = NumberRule::from_attributes(Some("1.9"), Some("2.6"), false, false);
        assert!(!volts.integer);
        assert_eq!(volts.inputmode(), "decimal");
        let any = NumberRule::from_attributes(None, None, false, true);
        assert_eq!((any.min, any.integer, any.optional), (None, false, true));
        assert_eq!(any.inputmode(), "text", "negative values need a minus key");
        let unparsable = NumberRule::from_attributes(Some(""), Some("any"), false, false);
        assert_eq!((unparsable.min, unparsable.max), (None, None));
    }

    #[test]
    fn numbers_are_shown_without_a_trailing_zero() {
        assert_eq!(format_number(20.0), "20");
        assert_eq!(format_number(2.25), "2.25");
        assert_eq!(format_number(-0.5), "-0.5");
    }

    #[test]
    fn a_form_names_its_first_unusable_field() {
        let mut errors = NumberFormErrors::new();
        assert_eq!(form_problem(&errors), None);
        errors.insert("Pressure ceiling".into(), "Required".into());
        assert_eq!(
            form_problem(&errors).as_deref(),
            Some("Pressure ceiling: Required")
        );
    }
}
