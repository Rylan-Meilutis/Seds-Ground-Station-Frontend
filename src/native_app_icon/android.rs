use super::ICONS;
use crate::telemetry_dashboard::proximity_native::call_class;
use ::jni::objects::JValue;

const CLASS: &str = "com.ubseds.gs26.AppIconBridge";

pub(super) fn current() -> Result<String, String> {
    let index = call_class(
        CLASS,
        "current",
        "(Landroid/content/Context;)I",
        &[],
        |_, v| v.i().ok(),
    );
    index
        .and_then(|i| ICONS.get(usize::try_from(i).ok()?))
        .map(|icon| icon.id.to_owned())
        .ok_or_else(|| "Android could not read the active launcher icon.".to_owned())
}

pub(super) fn apply(id: &str) -> Result<(), String> {
    let index = ICONS
        .iter()
        .position(|icon| icon.id == id)
        .ok_or_else(|| "Unknown launcher icon.".to_owned())? as i32;
    let actual = call_class(
        CLASS,
        "apply",
        "(Landroid/content/Context;I)I",
        &[JValue::Int(index)],
        |_, v| v.i().ok(),
    );
    if actual == Some(index) {
        Ok(())
    } else {
        Err("Android could not confirm the launcher icon change.".to_owned())
    }
}
