//! Installers create real Shell Links. Retain any link the user removed or customized.
use crate::native_storage::atomic_write;
use std::ffi::OsString;
use std::fs;
use std::io;
use std::path::{Path, PathBuf};

fn optional(path: &Path) -> io::Result<Option<Vec<u8>>> {
    match fs::read(path) {
        Ok(bytes) => Ok(Some(bytes)),
        Err(error) if error.kind() == io::ErrorKind::NotFound => Ok(None),
        Err(error) => Err(error),
    }
}

fn installed_path(bytes: &[u8]) -> io::Result<PathBuf> {
    let bytes = bytes.strip_prefix(&[0xff, 0xfe]).unwrap_or(bytes);
    if bytes.len() % 2 != 0 {
        return Err(io::Error::other("Invalid shortcut path"));
    }
    let units: Vec<u16> = bytes
        .chunks_exact(2)
        .map(|p| u16::from_le_bytes([p[0], p[1]]))
        .collect();
    #[cfg(windows)]
    let name = {
        use std::os::windows::ffi::OsStringExt;
        OsString::from_wide(&units)
    };
    #[cfg(not(windows))]
    let name = OsString::from(
        String::from_utf16(&units).map_err(|_| io::Error::other("Invalid shortcut path"))?,
    );
    let path = PathBuf::from(name);
    if !path.is_absolute() {
        return Err(io::Error::other("Invalid shortcut path"));
    }
    Ok(path)
}

fn reconcile(folder: &Path, marker: &str, filename: &std::ffi::OsStr, id: &str) -> io::Result<()> {
    let Some(bytes) = optional(&folder.join(marker))? else {
        return Ok(());
    };
    let path = installed_path(&bytes)?;
    if !path
        .file_name()
        .is_some_and(|name| name.eq_ignore_ascii_case(filename))
    {
        return Err(io::Error::other("Unexpected installed shortcut"));
    }
    let metadata = match fs::symlink_metadata(&path) {
        Ok(metadata) => metadata,
        Err(error) if error.kind() == io::ErrorKind::NotFound => return Ok(()),
        Err(error) => return Err(error),
    };
    if !metadata.is_file() || metadata.len() > 128 * 1024 {
        return Ok(());
    }
    let Some(current) = optional(&path)? else {
        return Ok(());
    };
    let desired = fs::read(folder.join(id).with_extension("lnk"))?;
    // All Shell Links start with the 76-byte header and the standard ShellLink CLSID.
    let prefix = [
        76, 0, 0, 0, 1, 20, 2, 0, 0, 0, 0, 0, 192, 0, 0, 0, 0, 0, 0, 70,
    ];
    if desired.len() < 76 || !desired.starts_with(&prefix) {
        return Err(io::Error::other("Invalid installed shortcut template"));
    }
    if current == desired {
        return Ok(());
    }
    // The byte comparison preserves custom arguments, working directories, names and artwork.
    for entry in fs::read_dir(folder)? {
        let entry = entry?;
        if entry.path().extension().is_some_and(|ext| ext == "lnk")
            && entry.file_type()?.is_file()
            && entry.metadata()?.len() == current.len() as u64
            && fs::read(entry.path())? == current
        {
            return atomic_write(&path, &desired);
        }
    }
    Ok(())
}

pub(super) fn update(executable: &Path, id: &str) -> io::Result<()> {
    if id.is_empty()
        || !id
            .bytes()
            .all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'-' || b == b'_')
    {
        return Err(io::Error::other("Invalid installed icon identifier"));
    }
    let folder = executable
        .parent()
        .ok_or_else(|| io::Error::other("Application folder unavailable"))?
        .join("app-icons");
    let mut filename = executable
        .file_stem()
        .ok_or_else(|| io::Error::other("Invalid executable name"))?
        .to_owned();
    filename.push(".lnk");
    // A portable executable has no installer markers. No external process or shell is started.
    let menu = reconcile(&folder, "menu.path", &filename, id);
    let desktop = reconcile(&folder, "desktop.path", &filename, id);
    menu.and(desktop)
}

#[cfg(test)]
#[path = "windows_launcher_tests.rs"]
mod tests;
