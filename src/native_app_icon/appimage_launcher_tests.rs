// Generated desktop entries have opaque names. The running executable identifies their owner.
use super::*;

const GENERATED: &str = "appimagekit_12bd0d264e45942b702ce52d57b72b51-Example.desktop";

fn appimage_entry(file: &Path) -> String {
    ENTRY.replace(
        "Exec=ubseds-groundstation",
        &format!("Exec=\"{}\"", file.display()),
    )
}

fn choose(home: &Path, dirs: &[std::path::PathBuf], file: &Path, id: &str) {
    launcher::update_for_install(home, dirs, id, images(id).unwrap().window, Some(file)).unwrap();
}

#[test]
fn appimagekit_user_entry_matches_executable_and_restores_exactly() {
    let (_root, home, dirs) = roots("generated-user");
    let image = home.join("Station Example.AppImage");
    let foreign = dirs[0].join("Station Example.AppImage");
    fs::write(&image, b"fixture").unwrap();
    fs::write(&foreign, b"fixture").unwrap();
    let folder = home.join("applications");
    let owned = folder.join(GENERATED);
    let original = appimage_entry(&image).replace('\n', "\r\n");
    fs::write(&owned, &original).unwrap();
    fs::set_permissions(&owned, fs::Permissions::from_mode(0o751)).unwrap();
    let ignored = [
        (
            "appimagekit_other-Example.desktop",
            appimage_entry(&foreign),
        ),
        ("appimagekit_alias-Example.desktop", ENTRY.to_owned()),
        ("appimagekit_notes-Example.desktop.bak", original.clone()),
        ("Example.desktop", original.clone()),
    ];
    for (name, contents) in &ignored {
        fs::write(folder.join(name), contents).unwrap();
    }
    choose(&home, &dirs, &image, "dish");
    let selected = fs::read_to_string(&owned).unwrap();
    assert!(
        selected.contains("Icon=com.ubseds.gs26.choice.dish\r\n"),
        "generated entry still has its old icon"
    );
    assert!(selected.contains("[Desktop Action Inspect]\r\nIcon=action-icon"));
    for (name, contents) in &ignored {
        assert_eq!(fs::read_to_string(folder.join(name)).unwrap(), *contents);
    }
    choose(&home, &dirs, &image, DEFAULT);
    assert_eq!(fs::read_to_string(&owned).unwrap(), original);
    assert_eq!(
        fs::metadata(owned).unwrap().permissions().mode() & 0o777,
        0o751
    );
}

#[test]
fn appimagekit_system_override_refreshes_and_preserves_user_edits() {
    let (_root, home, dirs) = roots("generated-system");
    let image = home.join("Demo.AppImage");
    fs::write(&image, b"fixture").unwrap();
    let original = appimage_entry(&image);
    let system = dirs[0].join("applications").join(GENERATED);
    let user = home.join("applications").join(GENERATED);
    fs::write(&system, &original).unwrap();
    choose(&home, &dirs, &image, "dish");
    assert!(
        user.is_file(),
        "generated system launcher has no per-user override"
    );
    assert_eq!(fs::read_to_string(&system).unwrap(), original);
    let upgraded = original.replace("package-icon", "upgraded-icon");
    fs::write(&system, &upgraded).unwrap();
    choose(&home, &dirs, &image, "mono");
    choose(&home, &dirs, &image, DEFAULT);
    assert!(!user.exists());
    choose(&home, &dirs, &image, "dish");
    fs::write(
        &user,
        fs::read_to_string(&user)
            .unwrap()
            .replace("Name=Ground station", "Name=Personal"),
    )
    .unwrap();
    choose(&home, &dirs, &image, DEFAULT);
    assert_eq!(
        fs::read_to_string(&user).unwrap(),
        upgraded.replace("Name=Ground station", "Name=Personal")
    );
}

#[test]
fn appimagekit_symlinks_and_invalid_entries_do_not_block_the_owned_entry() {
    use std::os::unix::fs::symlink;

    let (_root, home, dirs) = roots("generated-shadow");
    let image = home.join("Demo.AppImage");
    fs::write(&image, b"fixture").unwrap();
    let source = home.join("original");
    let original = appimage_entry(&image);
    fs::write(&source, &original).unwrap();
    let user_dir = home.join("applications");
    let package = dirs[0].join("applications");
    let shadowed = "appimagekit_shadow.desktop";
    fs::write(package.join(shadowed), &original).unwrap();
    symlink(&source, user_dir.join(shadowed)).unwrap();
    symlink(&source, package.join("appimagekit_link.desktop")).unwrap();
    fs::write(user_dir.join("appimagekit_invalid.desktop"), [0xff]).unwrap();
    fs::write(user_dir.join(GENERATED), &original).unwrap();
    choose(&home, &dirs, &image, "mono");
    assert!(
        fs::read_to_string(user_dir.join(GENERATED))
            .unwrap()
            .contains("Icon=com.ubseds.gs26.choice.mono")
    );
    assert_eq!(fs::read_to_string(source).unwrap(), original);
    assert!(user_dir.join(shadowed).is_symlink());
    assert!(!user_dir.join("appimagekit_link.desktop").exists());
}

#[test]
fn appimagekit_index_reuses_names_and_rediscovers_new_or_removed_entries() {
    use std::os::unix::fs::MetadataExt;

    let (_root, home, dirs) = roots("generated-index");
    let image = home.join("Demo.AppImage");
    fs::write(&image, b"fixture").unwrap();
    let folder = home.join("applications");
    let path = folder.join(GENERATED);
    let index = home.join("gs26/appimage-desktop-index.json");
    choose(&home, &dirs, &image, "dish");
    let before = fs::metadata(&index).unwrap().ino();
    choose(&home, &dirs, &image, "mono");
    assert_eq!(
        fs::metadata(&index).unwrap().ino(),
        before,
        "stable directories should reuse the index"
    );

    fs::write(&path, appimage_entry(&image)).unwrap();
    choose(&home, &dirs, &image, "dish");
    let marked = fs::read_to_string(&path).unwrap();
    assert!(marked.contains("Icon=com.ubseds.gs26.choice.dish"));
    choose(&home, &dirs, &image, "dish"); // Cache the directory after the atomic icon replacement.
    let stable = fs::metadata(&index).unwrap().ino();
    let other = dirs[0].join("Demo.AppImage");
    fs::write(&other, b"unrelated").unwrap();
    let foreign = appimage_entry(&other);
    fs::write(&path, &foreign).unwrap(); // No directory timestamp change on an in-place edit.
    choose(&home, &dirs, &image, "pad");
    assert_eq!(fs::metadata(index).unwrap().ino(), stable);
    assert_eq!(
        fs::read_to_string(&path).unwrap(),
        foreign,
        "cached names still need a current executable match"
    );
    fs::remove_file(&path).unwrap();
    choose(&home, &dirs, &image, DEFAULT);
    assert!(!path.exists());
}

#[test]
fn appimagekit_shadowing_and_path_aliases_use_the_effective_executable() {
    use std::os::unix::fs::symlink;

    let (_root, home, mut dirs) = roots("generated-priority");
    let lower = home.join("low");
    fs::create_dir_all(lower.join("applications")).unwrap();
    dirs.push(lower.clone());
    let image = home.join("Demo.AppImage");
    let alias = home.join("My alias.AppImage");
    let other = home.join("Another.AppImage");
    fs::write(&image, b"fixture").unwrap();
    fs::write(&other, b"foreign").unwrap();
    symlink(&image, &alias).unwrap();
    let name = Path::new("applications").join(GENERATED);
    fs::write(lower.join(&name), appimage_entry(&alias)).unwrap();
    fs::write(dirs[0].join(&name), appimage_entry(&other)).unwrap();
    choose(&home, &dirs, &image, "mono");
    assert!(!home.join(&name).exists());
    fs::remove_file(dirs[0].join(&name)).unwrap();
    choose(&home, &dirs, &image, "mono");
    assert!(
        fs::read_to_string(home.join(&name))
            .unwrap()
            .contains("Icon=com.ubseds.gs26.choice.mono")
    );
    fs::write(lower.join(&name), appimage_entry(&other)).unwrap();
    choose(&home, &dirs, &image, "pad");
    assert!(
        !home.join(&name).exists(),
        "an untouched override must expose a replacement system app"
    );
    assert!(alias.is_symlink());
    assert_eq!(
        fs::read_to_string(lower.join(&name)).unwrap(),
        appimage_entry(&other)
    );
}

#[test]
fn appimagekit_index_preserves_a_user_symlink_and_rejects_path_components() {
    use std::os::unix::fs::symlink;

    let (_root, home, dirs) = roots("generated-index-keys");
    let image = home.join("Demo.AppImage");
    fs::write(&image, b"fixture").unwrap();
    let occupied = home.join("private-notes");
    fs::write(&occupied, b"custom").unwrap();
    let index = home.join("gs26/appimage-desktop-index.json");
    fs::create_dir_all(index.parent().unwrap()).unwrap();
    symlink(&occupied, &index).unwrap();
    let folder = home.join("applications");
    let launcher = folder.join(GENERATED);
    fs::write(&launcher, appimage_entry(&image)).unwrap();
    choose(&home, &dirs, &image, "dish");
    assert!(
        fs::read_to_string(&launcher)
            .unwrap()
            .contains(".choice.dish")
    );
    assert_eq!(fs::read(&occupied).unwrap(), b"custom");
    assert!(index.is_symlink());

    fs::remove_file(&index).unwrap();
    fs::create_dir(folder.join("appimagekit_inside")).unwrap();
    choose(&home, &dirs, &image, "dish");
    let unrelated = home.join("foreign.desktop");
    let contents = appimage_entry(&image);
    fs::write(&unrelated, &contents).unwrap();
    let mut cache: serde_json::Value = serde_json::from_slice(&fs::read(&index).unwrap()).unwrap();
    cache["names"]
        .as_array_mut()
        .unwrap()
        .push("appimagekit_inside/../../foreign.desktop".into());
    fs::write(&index, serde_json::to_vec(&cache).unwrap()).unwrap();
    choose(&home, &dirs, &image, "mono");
    assert_eq!(fs::read_to_string(unrelated).unwrap(), contents);
}
