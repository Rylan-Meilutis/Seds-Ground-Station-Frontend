//! Device-owned app icons. Read the system again before reporting a change.
pub(crate) struct Icon {
    pub(crate) id: &'static str,
    pub(crate) names: [&'static str; 3],
    pub(crate) preview: &'static [u8],
}
include!(concat!(env!("OUT_DIR"), "/native_app_icons.rs"));

#[cfg(target_os = "android")]
mod android;
#[cfg(any(target_os = "ios", target_os = "macos"))]
mod apple;

/// What the system says when it has no icon control at all (as opposed to a
/// read or a change that failed): the picker is hidden there.
pub(crate) const UNSUPPORTED: &[&str] = &[
    "This system does not provide an app icon control.",
    // iOS without alternate icons (AppIconShim.m).
    "This device cannot change the Home Screen icon.",
    // A WebView without the native bridge (apple.rs).
    "This app has no app icon control.",
];

pub(crate) fn unsupported(reason: &str) -> bool {
    UNSUPPORTED.contains(&reason)
}

pub(crate) fn find(id: &str) -> Option<&'static Icon> {
    ICONS.iter().find(|icon| icon.id == id)
}

async fn reported_id() -> Result<String, String> {
    #[cfg(any(target_os = "linux", target_os = "windows"))]
    let result = crate::desktop_app_icon::current();
    #[cfg(any(target_os = "ios", target_os = "macos"))]
    let result = apple::current().await;
    #[cfg(target_os = "android")]
    let result = android::current();
    #[cfg(not(any(
        target_os = "android",
        target_os = "ios",
        target_os = "macos",
        target_os = "linux",
        target_os = "windows"
    )))]
    let result: Result<String, String> = Err(UNSUPPORTED[0].into());
    result
}

async fn resolve_reported(
    id: String,
    retired: &[&str],
    restore_default: impl Future<Output = Result<String, String>>,
) -> Result<String, String> {
    if find(&id).is_some() {
        return Ok(id);
    }
    if retired.contains(&id.as_str()) {
        return restore_default.await;
    }
    Err("The device reported an unknown app icon.".into())
}

pub(crate) async fn current() -> Result<String, String> {
    let id = reported_id().await?;
    resolve_reported(id, RETIRED, apply(ICONS[0].id)).await
}

pub(crate) async fn apply(id: &str) -> Result<String, String> {
    let icon = find(id).ok_or_else(|| "This app icon is unavailable.".to_owned())?;
    #[cfg(any(target_os = "linux", target_os = "windows"))]
    crate::desktop_app_icon::apply(icon.id)?;
    #[cfg(target_os = "windows")]
    crate::desktop_app_icon::sync_windows_shortcuts().await?;
    #[cfg(any(target_os = "ios", target_os = "macos"))]
    apple::apply(icon.id).await?;
    #[cfg(target_os = "android")]
    android::apply(icon.id)?;
    let actual = reported_id().await?;
    if actual == id {
        Ok(actual)
    } else {
        Err("The device did not confirm the selected app icon.".into())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[tokio::test]
    async fn unknown_icon_never_reaches_the_device() {
        assert!(find("outside-the-catalog").is_none());
        assert_eq!(
            apply("outside-the-catalog").await,
            Err("This app icon is unavailable.".into())
        );
    }

    #[tokio::test]
    async fn an_update_restores_only_a_declared_retired_icon_with_device_confirmation() {
        let retired = ["previous"];
        let unused =
            || async { panic!("a current or unrecognized choice must never switch the icon") };
        assert_eq!(
            resolve_reported("dish".into(), &retired, unused()).await,
            Ok("dish".into())
        );
        assert!(
            resolve_reported("unexpected".into(), &retired, unused())
                .await
                .is_err()
        );
        assert_eq!(
            resolve_reported("previous".into(), &retired, async { Ok("station".into()) }).await,
            Ok("station".into())
        );
        assert_eq!(
            resolve_reported("previous".into(), &retired, async {
                Err("Device refused.".into())
            })
            .await,
            Err("Device refused.".into())
        );
    }

    #[test]
    fn embedded_previews_are_distinct_existing_pngs() {
        let mut pictures = std::collections::HashSet::new();
        for icon in ICONS {
            assert_eq!(icon.preview.get(..8), Some(b"\x89PNG\r\n\x1a\n".as_slice()));
            assert!(pictures.insert(icon.preview), "{}", icon.id);
        }
        assert_eq!(pictures.len(), 6);
    }
}
