//! Window icons and the app-wide appearance preference on Linux and Windows.
use crate::native_storage::{atomic_write, transaction_lock};
use dioxus_desktop::tao::window::{Icon, Window, WindowBuilder};
use std::{fs, io, path::Path};

#[cfg(target_os = "linux")]
#[path = "linux_launcher.rs"]
mod launcher;
#[cfg(any(test, target_os = "windows"))]
#[path = "windows_launcher.rs"]
mod windows_launcher;

const DEFAULT: &str = "station";

/// The sizes supplied for each target by scripts/generate_app_icons.py.
struct Images {
    window: &'static [u8],
    #[cfg(target_os = "windows")]
    taskbar: &'static [u8],
}

fn images(id: &str) -> Option<Images> {
    macro_rules! supplied {
        ($name:literal) => {
            Images {
                #[cfg(target_os = "linux")]
                window: include_bytes!(concat!("../../icons/app/", $name, "/256.png")),
                #[cfg(target_os = "windows")]
                window: include_bytes!(concat!("../../icons/app/", $name, "/32.png")),
                #[cfg(target_os = "windows")]
                taskbar: include_bytes!(concat!("../../icons/app/", $name, "/64.png")),
            }
        };
    }
    Some(match id {
        "station" => supplied!("station"),
        "light" => supplied!("light"),
        "dish" => supplied!("dish"),
        "pad" => supplied!("pad"),
        "mono" => supplied!("mono"),
        "ubseds" => supplied!("ubseds"),
        _ => return None,
    })
}

fn picture(png: &[u8]) -> Result<Icon, String> {
    let decoded = image::load_from_memory_with_format(png, image::ImageFormat::Png)
        .map_err(|_| "The app icon could not be read.")?
        .into_rgba8();
    let (width, height) = decoded.dimensions();
    Icon::from_rgba(decoded.into_raw(), width, height)
        .map_err(|_| "The app icon could not be displayed.".into())
}

fn data_home() -> Result<std::path::PathBuf, String> {
    dirs::data_local_dir()
        .filter(|path| path.is_absolute())
        .ok_or_else(|| "The device settings folder is unavailable.".into())
}

fn preference(home: &Path) -> std::path::PathBuf {
    home.join("gs26/app-icon-choice")
}

fn saved(home: &Path) -> io::Result<String> {
    match fs::read_to_string(preference(home)) {
        Ok(id) if images(&id).is_some() => Ok(id),
        Ok(_) => Ok(DEFAULT.into()),
        Err(e) if e.kind() == io::ErrorKind::NotFound => Ok(DEFAULT.into()),
        Err(e) => Err(e),
    }
}

pub(crate) fn current() -> Result<String, String> {
    saved(&data_home()?).map_err(|_| "The saved app icon could not be read.".into())
}

#[cfg(target_os = "linux")]
fn launcher(home: &Path, id: &str, image: &Images) -> io::Result<()> {
    launcher::update(home, &launcher::system_dirs(), id, image.window)
}

#[cfg(target_os = "windows")]
fn reconcile_windows_shortcuts(home: &Path) -> io::Result<()> {
    // All processes resolve the latest committed choice under the *shortcut* lock.
    // A slow shell folder must not hold the preference lock used by the window.
    let _lock = transaction_lock(&home.join("gs26/app-icon-shortcuts"))?;
    windows_launcher::update(&std::env::current_exe()?, &saved(home)?)
}

#[cfg(target_os = "windows")]
pub(crate) async fn sync_windows_shortcuts() -> Result<(), String> {
    const PARTIAL: &str = "The window icon changed. An installed shortcut could not be updated.";
    let home = data_home().map_err(|_| PARTIAL.to_owned())?;
    tokio::task::spawn_blocking(move || reconcile_windows_shortcuts(&home))
        .await
        .map_err(|_| PARTIAL.to_owned())?
        .map_err(|_| PARTIAL.to_owned())
}

/// Open the window with its saved icon. On Windows the independent shell update runs in the background.
pub(crate) fn startup_window(builder: WindowBuilder) -> WindowBuilder {
    let selected = data_home().ok().and_then(|home| {
        #[cfg(target_os = "linux")]
        let _lock = transaction_lock(&preference(&home)).ok()?;
        let id = saved(&home).ok()?;
        let image = images(&id)?;
        #[cfg(target_os = "linux")]
        if launcher::startup(&home, &launcher::system_dirs(), &id, image.window).is_err() {
            crate::debug_log::append("[app icon] could not update the application menu");
        }
        #[cfg(target_os = "windows")]
        if std::thread::Builder::new()
            .name("app shortcut icons".into())
            .spawn(move || {
                if reconcile_windows_shortcuts(&home).is_err() {
                    crate::debug_log::append("[app icon] could not update an installed shortcut");
                }
            })
            .is_err()
        {
            crate::debug_log::append("[app icon] could not start shortcut reconciliation");
        }
        Some(image)
    });
    let Some(image) = selected.or_else(|| images(DEFAULT)) else {
        return builder;
    };
    let builder = builder.with_window_icon(picture(image.window).ok());
    #[cfg(target_os = "windows")]
    let builder = {
        use dioxus_desktop::tao::platform::windows::WindowBuilderExtWindows;
        builder.with_taskbar_icon(picture(image.taskbar).ok())
    };
    builder
}

fn set(window: &Window, home: &Path, id: &str) -> Result<(), String> {
    let image = images(id).ok_or("This app icon is unavailable.")?;
    let small = picture(image.window)?;
    #[cfg(target_os = "windows")]
    let large = picture(image.taskbar)?;
    let file = preference(home);
    let _lock = transaction_lock(&file).map_err(|_| "The app icon could not be saved.")?;
    #[cfg(target_os = "linux")]
    let old = saved(home).map_err(|_| "The saved app icon could not be read.")?;
    #[cfg(target_os = "linux")]
    let result = launcher(home, id, &image).and_then(|()| atomic_write(&file, id.as_bytes()));
    #[cfg(target_os = "windows")]
    let result = atomic_write(&file, id.as_bytes());
    if result.is_err() {
        #[cfg(target_os = "linux")]
        if let Some(original) = images(&old) {
            let _ = launcher(home, &old, &original);
        }
        return Err("The device could not save the app icon.".into());
    }
    window.set_window_icon(Some(small));
    #[cfg(target_os = "windows")]
    {
        use dioxus_desktop::tao::platform::windows::WindowExtWindows;
        window.set_taskbar_icon(Some(large));
    }
    Ok(())
}

pub(crate) fn apply(id: &str) -> Result<(), String> {
    let window = dioxus::prelude::try_consume_context::<dioxus_desktop::DesktopContext>()
        .ok_or("The app window is unavailable.")?;
    set(&window.window, &data_home()?, id)
}

#[cfg(test)]
#[path = "desktop_tests.rs"]
mod tests;
