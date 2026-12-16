//! Change only this app's installed desktop entry. Package files are read-only.
use crate::native_storage::{atomic_write, remove_durable};
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use std::{
    collections::BTreeSet,
    env, fs, io,
    ops::Range,
    path::{Path, PathBuf},
};

const ENTRIES: [&str; 2] = ["ubseds-groundstation.desktop", "com.ubseds.gs26.desktop"];
const MARKER: &str = "# UBSEDS app icon ";
const THEME_PREFIX: &str = "com.ubseds.gs26.choice.";

pub(super) fn system_dirs() -> Vec<PathBuf> {
    let dirs = env::var_os("XDG_DATA_DIRS")
        .filter(|s| !s.is_empty())
        .unwrap_or_else(|| "/usr/local/share:/usr/share".into());
    env::split_paths(&dirs)
        .filter(|p| p.is_absolute())
        .collect()
}

/// Keep the original Icon value and whether this app created the override.
/// A digest distinguishes subsequent user edits from an untouched package copy.
#[derive(Serialize, Deserialize)]
struct Previous {
    icon: String,
    package_hash: Option<String>,
}

fn hash(text: &str) -> String {
    Sha256::digest(text.as_bytes())
        .iter()
        .map(|b| format!("{b:02x}"))
        .collect()
}

/// GLib decodes the key-file escaping first and the quoted argument second.
/// Nothing from the Exec line is executed.
fn current_appimage(entry: &str, running: Option<&Path>) -> bool {
    use std::os::unix::fs::MetadataExt;
    use webkit2gtk::glib::{KeyFile, KeyFileFlags, shell_parse_argv};
    let Some(running) = running.filter(|p| p.is_absolute()) else {
        return false;
    };
    let keys = KeyFile::new();
    if keys.load_from_data(entry, KeyFileFlags::NONE).is_err() {
        return false;
    }
    let Some(args) = keys
        .string("Desktop Entry", "Exec")
        .ok()
        .and_then(|value| shell_parse_argv(value.as_str()).ok())
    else {
        return false;
    };
    let Some(executable) = args.first().map(Path::new).filter(|p| p.is_absolute()) else {
        return false;
    };
    let (Ok(expected), Ok(actual)) = (fs::metadata(running), fs::metadata(executable)) else {
        return false;
    };
    expected.is_file()
        && actual.is_file()
        && expected.dev() == actual.dev()
        && expected.ino() == actual.ino()
}

/// Byte range of the main Icon value, leaving Desktop Action groups, translations,
/// comments, line endings and the rest of the installed entry intact.
fn icon_value(entry: &str, appimage: Option<&Path>, generated: bool) -> Option<Range<usize>> {
    let mut main = false;
    let mut application = false;
    let mut own = false;
    let mut icon = None;
    let mut offset = 0;
    for raw in entry.split_inclusive('\n') {
        let line = raw.trim_end_matches(['\n', '\r']);
        if line.starts_with('[') {
            main = line == "[Desktop Entry]";
        } else if main {
            if let Some(value) = line.strip_prefix("Exec=") {
                let executable = value.split_ascii_whitespace().next().unwrap_or("");
                own = matches!(
                    executable,
                    "ubseds-groundstation" | "/usr/bin/ubseds-groundstation"
                );
            } else if line == "Type=Application" {
                application = true;
            } else if line.starts_with("Icon=") {
                if icon.is_some() {
                    return None;
                }
                icon = Some(offset + 5..offset + line.len());
            }
        }
        offset += raw.len();
    }
    if application && ((!generated && own) || current_appimage(entry, appimage)) {
        icon
    } else {
        None
    }
}

fn installed(path: &Path, generated: bool) -> io::Result<Option<String>> {
    if generated {
        match fs::symlink_metadata(path) {
            Ok(meta) if !meta.file_type().is_file() => {
                return Err(io::ErrorKind::InvalidInput.into());
            }
            Err(e) if e.kind() == io::ErrorKind::NotFound => return Ok(None),
            Err(e) => return Err(e),
            _ => {}
        }
    }
    match fs::read_to_string(path) {
        Ok(text) => Ok(Some(text)),
        Err(error) if error.kind() == io::ErrorKind::NotFound => Ok(None),
        Err(error) => Err(error),
    }
}

fn system_entry(
    home: &Path,
    dirs: &[PathBuf],
    name: &str,
    generated: bool,
) -> io::Result<Option<String>> {
    for dir in dirs.iter().filter(|dir| dir.as_path() != home) {
        match installed(&dir.join("applications").join(name), generated) {
            Ok(None) => continue,
            // A special or unreadable higher-priority entry still shadows lower directories.
            Err(_) if generated => return Ok(None),
            result => return result,
        }
    }
    Ok(None)
}

fn replace(path: &Path, text: &str) -> io::Result<()> {
    let permissions = fs::metadata(path).ok().map(|m| m.permissions());
    atomic_write(path, text.as_bytes())?;
    if let Some(permissions) = permissions {
        fs::set_permissions(path, permissions)?;
    }
    Ok(())
}

fn ensure_picture(home: &Path, name: &str, png: &[u8]) -> io::Result<()> {
    let file = home
        .join("icons/hicolor/256x256/apps")
        .join(format!("{name}.png"));
    match fs::symlink_metadata(&file) {
        Ok(metadata) if metadata.file_type().is_file() && fs::read(&file)? == png => {}
        Ok(_) => {
            return Err(io::Error::new(
                io::ErrorKind::AlreadyExists,
                "unrelated artwork",
            ));
        }
        Err(e) if e.kind() == io::ErrorKind::NotFound => atomic_write(&file, png)?,
        Err(e) => return Err(e),
    }
    Ok(())
}

fn update_entry(
    home: &Path,
    dirs: &[PathBuf],
    name: &str,
    id: &str,
    png: &[u8],
    appimage: Option<&Path>,
) -> io::Result<()> {
    let generated = generated_name(name);
    let user = home.join("applications").join(name);
    if fs::symlink_metadata(&user).is_ok_and(|metadata| !metadata.file_type().is_file()) {
        if generated {
            return Ok(());
        }
        return Err(io::Error::new(
            io::ErrorKind::InvalidInput,
            "non-regular desktop entry",
        ));
    }
    let existing = match installed(&user, generated) {
        Err(_) if generated => return Ok(()),
        result => result?,
    };
    let package = system_entry(home, dirs, name, generated)?;
    let mut from_package = existing.is_none();
    let mut original = match existing.as_ref().or(package.as_ref()) {
        Some(text) => text.clone(),
        None => return Ok(()),
    };
    let mut managed = false;
    if let Some((header, body)) = original.split_once('\n')
        && let Some(data) = header.strip_prefix(MARKER)
    {
        let Some(range) = icon_value(body, appimage, generated) else {
            return Ok(());
        };
        let previous: Previous = match serde_json::from_str(data) {
            Ok(previous) => previous,
            Err(_) if generated => return Ok(()),
            Err(error) => return Err(io::Error::other(error)),
        };
        let mut restored = body.to_owned();
        if body[range.clone()].starts_with(THEME_PREFIX) {
            restored.replace_range(range, &previous.icon);
        }
        from_package = previous.package_hash.as_deref() == Some(&hash(&restored));
        managed = true;
        if from_package && (package.is_none() || id == super::DEFAULT) {
            remove_durable(&user)?;
            return Ok(());
        }
        if generated
            && from_package
            && package
                .as_ref()
                .is_some_and(|p| icon_value(p, appimage, true).is_none())
        {
            // The system now owns this desktop ID for a different application.
            return remove_durable(&user);
        }
        original = if from_package {
            package.clone().unwrap_or(restored)
        } else {
            restored
        };
    }
    let Some(range) = icon_value(&original, appimage, generated) else {
        return Ok(());
    };
    if id == super::DEFAULT {
        if managed {
            replace(&user, &original)?;
        }
        return Ok(());
    }
    let theme_name = format!("{THEME_PREFIX}{id}");
    ensure_picture(home, &theme_name, png)?;
    let previous = Previous {
        icon: original[range.clone()].to_owned(),
        package_hash: from_package.then(|| hash(&original)),
    };
    original.replace_range(range, &theme_name);
    let header = serde_json::to_string(&previous).map_err(io::Error::other)?;
    let result = format!("{MARKER}{header}\n{original}");
    if existing.as_deref() != Some(result.as_str()) {
        replace(&user, &result)?;
    }
    Ok(())
}

fn generated_name(name: &str) -> bool {
    name.starts_with("appimagekit_") && name.ends_with(".desktop")
}

fn generated_ids(home: &Path, dirs: &[PathBuf]) -> BTreeSet<String> {
    std::iter::once(home)
        .chain(dirs.iter().map(PathBuf::as_path))
        .filter_map(|dir| fs::read_dir(dir.join("applications")).ok())
        .flatten()
        .filter_map(|entry| entry.ok()?.file_name().into_string().ok())
        .filter(|name| generated_name(name))
        .collect()
}

/// Cache candidate names, never authorization or Icon values. An in-place edit to a
/// desktop file must be rechecked even when its containing directory did not change.
#[derive(Serialize, Deserialize, PartialEq)]
struct DirectoryStamp {
    path: PathBuf,
    device: u64,
    inode: u64,
    modified: (i64, i64),
}

#[derive(Serialize, Deserialize)]
struct EntryIndex {
    directories: Vec<DirectoryStamp>,
    names: BTreeSet<String>,
}

fn directory_stamps(home: &Path, dirs: &[PathBuf]) -> Vec<DirectoryStamp> {
    use std::os::unix::fs::MetadataExt;
    std::iter::once(home)
        .chain(dirs.iter().map(PathBuf::as_path))
        .filter_map(|dir| {
            let path = dir.join("applications");
            let metadata = fs::metadata(&path).ok()?;
            Some(DirectoryStamp {
                path,
                device: metadata.dev(),
                inode: metadata.ino(),
                modified: (metadata.mtime(), metadata.mtime_nsec()),
            })
        })
        .collect()
}

pub(super) fn update(home: &Path, dirs: &[PathBuf], id: &str, png: &[u8]) -> io::Result<()> {
    let appimage = env::var_os("APPIMAGE").map(PathBuf::from);
    update_for_install(home, dirs, id, png, appimage.as_deref())
}

pub(super) fn startup(home: &Path, dirs: &[PathBuf], id: &str, png: &[u8]) -> io::Result<()> {
    let appimage = env::var_os("APPIMAGE").map(PathBuf::from);
    reconcile(home, dirs, id, png, appimage.as_deref(), true)
}

pub(super) fn update_for_install(
    home: &Path,
    dirs: &[PathBuf],
    id: &str,
    png: &[u8],
    appimage: Option<&Path>,
) -> io::Result<()> {
    reconcile(home, dirs, id, png, appimage, false)
}

fn reconcile(
    home: &Path,
    dirs: &[PathBuf],
    id: &str,
    png: &[u8],
    appimage: Option<&Path>,
    startup: bool,
) -> io::Result<()> {
    for name in ENTRIES {
        update_entry(home, dirs, name, id, png, appimage)?;
    }
    let Some(file) = appimage.filter(|p| p.is_absolute() && p.is_file()) else {
        return Ok(());
    };
    let cache = home.join("gs26/appimage-desktop-index.json");
    let metadata = fs::symlink_metadata(&cache);
    // A normal first launch has only the packaged icon. No generated entries need editing.
    if startup
        && id == super::DEFAULT
        && metadata
            .as_ref()
            .is_err_and(|e| e.kind() == io::ErrorKind::NotFound)
    {
        return Ok(());
    }
    let writable_cache = metadata.as_ref().map_or_else(
        |e| e.kind() == io::ErrorKind::NotFound,
        |m| m.file_type().is_file(),
    );
    let directories = directory_stamps(home, dirs);
    let index = writable_cache
        .then(|| fs::read(&cache).ok())
        .flatten()
        .and_then(|bytes| serde_json::from_slice::<EntryIndex>(&bytes).ok());
    let reusable = index.filter(|old| old.directories == directories);
    let names = if let Some(index) = reusable {
        index.names
    } else {
        let names = generated_ids(home, dirs);
        // Snapshot directory metadata before scanning. A concurrent registration or
        // our own creation of an override will trigger rediscovery on the next call.
        if writable_cache
            && let Ok(bytes) = serde_json::to_vec(&EntryIndex {
                directories,
                names: names.clone(),
            })
        {
            let _ = atomic_write(&cache, &bytes);
        }
        names
    };
    for name in names {
        // A cache file is only a hint. Recheck its basename, effective entry and executable.
        if generated_name(&name)
            && Path::new(&name)
                .file_name()
                .is_some_and(|base| base == name.as_str())
        {
            update_entry(home, dirs, &name, id, png, Some(file))?;
        }
    }
    Ok(())
}
