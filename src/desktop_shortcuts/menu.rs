//! Native application menus use the Dioxus desktop package's existing toolkit.
use dioxus_desktop::muda::{
    Menu, MenuItem, PredefinedMenuItem, Submenu,
    accelerator::{Accelerator, Code, Modifiers},
};

pub(super) fn platform() -> &'static str {
    if cfg!(target_os = "macos") {
        return "mac";
    }
    if cfg!(target_os = "windows") {
        return "windows";
    }
    let desktop = std::env::var("XDG_CURRENT_DESKTOP")
        .unwrap_or_default()
        .to_ascii_lowercase();
    if desktop
        .split(':')
        .any(|name| name == "kde" || name == "plasma")
    {
        "kde"
    } else if desktop.split(':').any(|name| name == "gnome") {
        "gnome"
    } else {
        "linux"
    }
}

fn item(id: &str, label: &str, keys: Option<(Modifiers, Code)>) -> MenuItem {
    MenuItem::with_id(
        format!("gs26-desktop-{id}"),
        label,
        true,
        keys.map(|(mods, code)| Accelerator::new(Some(mods), code)),
    )
}

/// Use standard native editing and window menu items where the toolkit supports them.
pub(crate) fn build() -> dioxus_desktop::muda::Result<Menu> {
    let system = platform();
    let mac = system == "mac";
    let linux = matches!(system, "gnome" | "kde" | "linux");
    let cmd = if mac {
        Modifiers::SUPER
    } else {
        Modifiers::CONTROL
    };
    let empty = Modifiers::empty();
    let menu = Menu::new();
    let file = Submenu::new(
        if mac {
            crate::app::APP_DISPLAY_NAME
        } else {
            "File"
        },
        true,
    );
    let edit = Submenu::new("Edit", true);
    let view = Submenu::new("View", true);
    let help = Submenu::new("Help", true);
    let options = if linux {
        "Preferences…"
    } else {
        "Settings…"
    };
    let pref_keys = match system {
        "mac" | "gnome" => Some((cmd, Code::Comma)),
        "kde" => Some((cmd | Modifiers::SHIFT, Code::Comma)),
        _ => None,
    };
    file.append(&item("settings", options, pref_keys))?;
    file.append(&PredefinedMenuItem::separator())?;
    if mac {
        file.append_items(&[
            &PredefinedMenuItem::hide(None),
            &PredefinedMenuItem::hide_others(None),
            &PredefinedMenuItem::show_all(None),
            &PredefinedMenuItem::separator(),
            &PredefinedMenuItem::close_window(None),
            &PredefinedMenuItem::quit(None),
        ])?;
    } else {
        file.append(&item("close", "Close window", Some((cmd, Code::KeyW))))?;
        if linux {
            file.append(&item("quit", "Quit", Some((cmd, Code::KeyQ))))?;
        }
    }
    edit.append_items(&[
        &PredefinedMenuItem::undo(None),
        &PredefinedMenuItem::redo(None),
        &PredefinedMenuItem::separator(),
        &PredefinedMenuItem::cut(None),
        &PredefinedMenuItem::copy(None),
        &PredefinedMenuItem::paste(None),
        &PredefinedMenuItem::select_all(None),
    ])?;
    edit.append(&item("find", "Find", Some((cmd, Code::KeyF))))?;
    view.append(&item("reload", "Reload", Some((cmd, Code::KeyR))))?;
    view.append(&item(
        "fullscreen",
        "Full screen",
        Some(if mac {
            (cmd | Modifiers::CONTROL, Code::KeyF)
        } else {
            (empty, Code::F11)
        }),
    ))?;
    let pages = Submenu::new("Sidebar pages", true);
    for (i, key) in [
        Code::Digit1,
        Code::Digit2,
        Code::Digit3,
        Code::Digit4,
        Code::Digit5,
        Code::Digit6,
        Code::Digit7,
        Code::Digit8,
        Code::Digit9,
    ]
    .into_iter()
    .enumerate()
    {
        pages.append(&item(
            &format!("tab-{}", i + 1),
            &format!("Page {}", i + 1),
            Some((cmd, key)),
        ))?;
    }
    view.append(&pages)?;
    help.append(&item("help", "Keyboard shortcuts", None))?;
    if mac {
        let window = Submenu::new("Window", true);
        window.append_items(&[
            &PredefinedMenuItem::minimize(None),
            &PredefinedMenuItem::maximize(None),
        ])?;
        menu.append_items(&[&file, &edit, &view, &window, &help])?;
        #[cfg(target_os = "macos")]
        {
            window.set_as_windows_menu_for_nsapp();
            help.set_as_help_menu_for_nsapp();
        }
    } else {
        menu.append_items(&[&file, &edit, &view, &help])?;
    }
    if cfg!(debug_assertions) {
        help.append(&MenuItem::with_id(
            "dioxus-toggle-dev-tools",
            "Toggle Developer Tools",
            true,
            None,
        ))?;
        help.append(&MenuItem::with_id(
            "dioxus-float-top",
            "Float on Top (dev mode only)",
            true,
            None,
        ))?;
    }
    Ok(menu)
}
