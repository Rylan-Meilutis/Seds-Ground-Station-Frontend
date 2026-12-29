use super::*;

const IDS: [&str; 6] = ["station", "light", "dish", "pad", "mono", "ubseds"];

/// A test's own directory under the temporary directory, removed when the test ends, whether it
/// passes, fails or panics. A leftover of an earlier, killed run is removed first.
struct TempRoot(std::path::PathBuf);

impl TempRoot {
    fn new(name: &str) -> Self {
        let path = std::env::temp_dir().join(name);
        let _ = fs::remove_dir_all(&path);
        fs::create_dir_all(&path).unwrap();
        Self(path)
    }
}

impl Drop for TempRoot {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

#[test]
fn desktop_icon_all_packaged_choices_decode_and_unrecognized_ids_fall_back() {
    for id in IDS {
        let choice = images(id).unwrap();
        assert!(picture(choice.window).is_ok());
        #[cfg(target_os = "windows")]
        assert!(picture(choice.taskbar).is_ok());
    }
    assert!(images("../dish").is_none());
    let root = TempRoot::new(&format!("desktop-icon-{}-saved", std::process::id()));
    atomic_write(&preference(&root.0), b"retired").unwrap();
    assert_eq!(saved(&root.0).unwrap(), DEFAULT);
    atomic_write(&preference(&root.0), b"dish").unwrap();
    assert_eq!(saved(&root.0).unwrap(), "dish");
}

#[cfg(target_os = "linux")]
mod linux {
    use super::*;
    use std::os::unix::fs::PermissionsExt;

    mod appimagekit_tests {
        include!("appimage_launcher_tests.rs");
    }

    const ENTRY: &str = "[Desktop Entry]\nType=Application\nExec=ubseds-groundstation %f\nIcon=package-icon\nName=Ground station\n\n[Desktop Action Inspect]\nIcon=action-icon\n";

    /// The test keeps the returned TempRoot until it ends; dropping it removes everything.
    fn roots(test: &str) -> (TempRoot, std::path::PathBuf, Vec<std::path::PathBuf>) {
        let dir = TempRoot::new(&format!("icon-{}-{test}", std::process::id()));
        let package = dir.0.join("system");
        fs::create_dir_all(package.join("applications")).unwrap();
        let home = dir.0.join("user");
        fs::create_dir_all(home.join("applications")).unwrap();
        (dir, home, vec![package])
    }

    fn update(home: &Path, dirs: &[std::path::PathBuf], id: &str) {
        launcher::update(home, dirs, id, images(id).unwrap().window).unwrap();
    }

    #[test]
    fn desktop_icon_package_override_restores_and_refreshes_from_upgraded_package() {
        let (_root, home, dirs) = roots("installed");
        let name = "applications/ubseds-groundstation.desktop";
        fs::write(dirs[0].join(name), ENTRY).unwrap();
        update(&home, &dirs, "dish");
        let user = home.join(name);
        let selected = fs::read_to_string(&user).unwrap();
        assert!(selected.contains("Icon=com.ubseds.gs26.choice.dish\n"));
        assert!(selected.contains("[Desktop Action Inspect]\nIcon=action-icon"));
        assert_eq!(fs::read_to_string(dirs[0].join(name)).unwrap(), ENTRY);
        assert_eq!(
            fs::read(home.join("icons/hicolor/256x256/apps/com.ubseds.gs26.choice.dish.png"))
                .unwrap(),
            images("dish").unwrap().window
        );
        let upgraded = ENTRY.replace("Ground station", "Updated application");
        fs::write(dirs[0].join(name), &upgraded).unwrap();
        update(&home, &dirs, "mono");
        assert!(
            fs::read_to_string(&user)
                .unwrap()
                .contains("Updated application")
        );
        update(&home, &dirs, DEFAULT);
        assert!(!user.exists());
        assert_eq!(fs::read_to_string(dirs[0].join(name)).unwrap(), upgraded);
    }

    #[test]
    fn desktop_icon_user_launcher_restores_exactly_and_retains_its_permissions() {
        let (_root, home, dirs) = roots("custom");
        let file = home.join("applications/com.ubseds.gs26.desktop");
        let original = ENTRY.replace('\n', "\r\n");
        fs::write(&file, &original).unwrap();
        fs::set_permissions(&file, fs::Permissions::from_mode(0o754)).unwrap();
        for id in IDS {
            update(&home, &dirs, id);
        }
        update(&home, &dirs, DEFAULT);
        assert_eq!(fs::read_to_string(&file).unwrap(), original);
        assert_eq!(
            fs::metadata(file).unwrap().permissions().mode() & 0o777,
            0o754
        );
    }

    #[test]
    fn desktop_icon_preserves_custom_edits_during_selection() {
        let (_root, home, dirs) = roots("edits");
        let name = "applications/ubseds-groundstation.desktop";
        fs::write(dirs[0].join(name), ENTRY).unwrap();
        update(&home, &dirs, "light");
        let file = home.join(name);
        let edited = fs::read_to_string(&file)
            .unwrap()
            .replace("Ground station", "My name");
        fs::write(&file, edited).unwrap();
        update(&home, &dirs, DEFAULT);
        assert_eq!(
            fs::read_to_string(file).unwrap(),
            ENTRY.replace("Ground station", "My name")
        );
    }

    #[test]
    fn desktop_icon_matches_only_the_running_appimage_with_desktop_quoting() {
        let (_root, home, dirs) = roots("appimage");
        let current = home.join("Ground \"Station\".AppImage");
        let other = home.join("Another application.AppImage");
        fs::write(&current, b"fixture; never executed").unwrap();
        fs::write(&other, b"unrelated fixture").unwrap();
        let filename = "applications/com.ubseds.gs26.desktop";
        let quoted = current.to_str().unwrap().replace('"', r#"\\""#);
        let entry = ENTRY.replace("Exec=ubseds-groundstation", &format!("Exec=\"{quoted}\""));
        fs::write(dirs[0].join(filename), entry).unwrap();
        let png = images("dish").unwrap().window;
        for wrong in [None, Some(other.as_path()), Some(home.as_path())] {
            launcher::update_for_install(&home, &dirs, "dish", png, wrong).unwrap();
            assert!(!home.join(filename).exists());
        }
        launcher::update_for_install(&home, &dirs, "dish", png, Some(&current)).unwrap();
        assert!(
            fs::read_to_string(home.join(filename))
                .unwrap()
                .contains("Icon=com.ubseds.gs26.choice.dish")
        );
        launcher::update_for_install(&home, &dirs, DEFAULT, png, Some(&current)).unwrap();
        assert!(!home.join(filename).exists());
    }

    #[test]
    fn desktop_icon_never_changes_an_unrelated_or_absent_launcher() {
        let (_root, home, dirs) = roots("unrelated");
        let other = dirs[0].join("applications/other.desktop");
        fs::write(&other, ENTRY).unwrap();
        let reused = dirs[0].join("applications/ubseds-groundstation.desktop");
        let foreign = ENTRY.replace("Exec=ubseds-groundstation", "Exec=other");
        fs::write(&reused, &foreign).unwrap();
        update(&home, &dirs, "dish");
        assert_eq!(fs::read_dir(home.join("applications")).unwrap().count(), 0);
        assert!(!home.join("icons").exists());
        assert_eq!(fs::read_to_string(other).unwrap(), ENTRY);
        assert_eq!(fs::read_to_string(reused).unwrap(), foreign);
    }

    #[test]
    fn desktop_icon_preserves_unrelated_artwork_and_launcher_symlinks() {
        let (_root, home, dirs) = roots("conflicts");
        let name = "applications/ubseds-groundstation.desktop";
        fs::write(dirs[0].join(name), ENTRY).unwrap();
        let artwork = home.join("icons/hicolor/256x256/apps/com.ubseds.gs26.choice.pad.png");
        fs::create_dir_all(artwork.parent().unwrap()).unwrap();
        fs::write(&artwork, b"the user's original").unwrap();
        assert!(launcher::update(&home, &dirs, "pad", images("pad").unwrap().window).is_err());
        assert!(!home.join(name).exists());
        assert_eq!(fs::read(&artwork).unwrap(), b"the user's original");
        std::os::unix::fs::symlink(&artwork, home.join(name)).unwrap();
        assert!(launcher::update(&home, &dirs, "mono", images("mono").unwrap().window).is_err());
        assert!(home.join(name).is_symlink());
        assert_eq!(fs::read(artwork).unwrap(), b"the user's original");
    }
}

/// Runs in a dedicated temporary HOME and display. Re-run as a second process
/// with GS_ICON_SMOKE_PHASE=restart to check device persistence.
#[cfg(target_os = "linux")]
#[test]
#[ignore = "needs a local display and a temporary package fixture"]
fn desktop_icon_real_window_and_installed_launcher() {
    use dioxus_desktop::tao::{
        event_loop::EventLoopBuilder,
        platform::unix::{EventLoopBuilderExtUnix, WindowExtUnix},
    };
    use webkit2gtk::{
        gio::{
            DesktopAppInfo,
            prelude::{AppInfoExt, IconExt},
        },
        glib::{self, prelude::ObjectExt},
    };

    let home = data_home().unwrap();
    assert!(home.starts_with(std::env::var_os("GS_ICON_TEST_ROOT").expect("temporary root")));
    let phase = std::env::var("GS_ICON_SMOKE_PHASE").unwrap();
    let event_loop = EventLoopBuilder::new().with_any_thread(true).build();
    let window = startup_window(WindowBuilder::new().with_title("App icon appearance check"))
        .build(&event_loop)
        .unwrap();
    let context = glib::MainContext::default();
    let check = |id: &str| {
        let expected = image::load_from_memory(images(id).unwrap().window)
            .unwrap()
            .into_rgba8();
        let matches = || {
            let pixbuf = window
                .gtk_window()
                .property::<Option<glib::Object>>("icon")?;
            let bytes = pixbuf.property::<Option<glib::Bytes>>("pixel-bytes")?;
            Some(bytes.as_ref() == expected.as_raw().as_slice())
        };
        for _ in 0..100 {
            while context.pending() {
                context.iteration(false);
            }
            if matches() == Some(true) {
                return;
            }
            std::thread::sleep(std::time::Duration::from_millis(10));
        }
        panic!("the GTK window did not display the {id} drawing");
    };
    let desktop_id = std::env::var("GS_ICON_TEST_DESKTOP_ID")
        .unwrap_or_else(|_| "ubseds-groundstation.desktop".to_owned());
    let launcher_icon = || {
        let icon = DesktopAppInfo::new(&desktop_id).unwrap().icon().unwrap();
        IconExt::to_string(&icon).unwrap().to_string()
    };
    match phase.as_str() {
        "change" => {
            check("station");
            for id in ["light", "dish", "mono", "ubseds", "pad"] {
                set(&window, &home, id).unwrap();
                check(id);
                assert_eq!(current().unwrap(), id);
                assert_eq!(launcher_icon(), format!("com.ubseds.gs26.choice.{id}"));
            }
        }
        "restart" => {
            assert_eq!(current().unwrap(), "pad");
            check("pad");
            assert_eq!(launcher_icon(), "com.ubseds.gs26.choice.pad");
            set(&window, &home, DEFAULT).unwrap();
            check(DEFAULT);
            assert_eq!(launcher_icon(), "ubseds-groundstation");
            assert!(!home.join("applications").join(&desktop_id).exists());
        }
        _ => panic!("expected change or restart"),
    }
}
