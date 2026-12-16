use super::*;
use std::sync::atomic::{AtomicUsize, Ordering};
static SERIAL: AtomicUsize = AtomicUsize::new(0);
fn package_link(value: &[u8]) -> Vec<u8> {
    let mut bytes = vec![0; 76];
    bytes[..20].copy_from_slice(&[
        76, 0, 0, 0, 1, 20, 2, 0, 0, 0, 0, 0, 192, 0, 0, 0, 0, 0, 0, 70,
    ]);
    bytes.extend_from_slice(value);
    bytes
}
struct Fixture {
    house: PathBuf,
    executable: PathBuf,
    folder: PathBuf,
    menu: PathBuf,
    desktop: PathBuf,
}
impl Fixture {
    fn new() -> Self {
        let house = std::env::temp_dir().join(format!(
            "windows-shortcuts-{}-{}",
            std::process::id(),
            SERIAL.fetch_add(1, Ordering::Relaxed)
        ));
        let executable = house.join("Install/Application.exe");
        let folder = house.join("Install/app-icons");
        let menu = house.join("Menu/Application.lnk");
        let desktop = house.join("Büro/Application.lnk");
        fs::create_dir_all(&folder).unwrap();
        for (name, path) in [("menu.path", &menu), ("desktop.path", &desktop)] {
            fs::create_dir_all(path.parent().unwrap()).unwrap();
            let units = path
                .to_str()
                .unwrap()
                .encode_utf16()
                .flat_map(u16::to_le_bytes);
            let bom = (name == "desktop.path")
                .then_some([0xff, 0xfe])
                .into_iter()
                .flatten();
            fs::write(folder.join(name), bom.chain(units).collect::<Vec<_>>()).unwrap();
            fs::write(path, package_link(b"packaged default")).unwrap();
        }
        for (name, data) in [
            ("station", &b"packaged default"[..]),
            ("dish", b"packaged dish"),
            ("mono", b"packaged mono"),
        ] {
            fs::write(folder.join(name).with_extension("lnk"), package_link(data)).unwrap();
        }
        Self {
            house,
            executable,
            folder,
            menu,
            desktop,
        }
    }
}
impl Drop for Fixture {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.house);
    }
}
#[test]
fn installs_selected_artwork_and_leaves_unchanged_shortcuts_alone_after_restart() {
    let f = Fixture::new();
    update(&f.executable, "dish").unwrap();
    for path in [&f.menu, &f.desktop] {
        assert_eq!(fs::read(path).unwrap(), package_link(b"packaged dish"));
    }
    let modified = fs::metadata(&f.menu).unwrap().modified().unwrap();
    update(&f.executable, "dish").unwrap();
    assert_eq!(fs::metadata(&f.menu).unwrap().modified().unwrap(), modified);
    update(&f.executable, "station").unwrap();
    for path in [&f.menu, &f.desktop] {
        assert_eq!(fs::read(path).unwrap(), package_link(b"packaged default"));
    }
}
#[test]
fn preserves_deleted_and_customized_shortcuts() {
    let f = Fixture::new();
    fs::write(&f.menu, b"custom arguments").unwrap();
    fs::remove_file(&f.desktop).unwrap();
    update(&f.executable, "dish").unwrap();
    assert_eq!(fs::read(&f.menu).unwrap(), b"custom arguments");
    assert!(!f.desktop.exists());
}
#[test]
fn portable_executable_needs_no_shell_and_optional_install_data_has_a_distinct_error() {
    let f = Fixture::new();
    update(&f.house.join("Portable/Application.exe"), "mono").unwrap();
    assert!(update(&f.executable, "../outside").is_err());
    fs::write(f.folder.join("mono.lnk"), b"broken resource").unwrap();
    assert!(update(&f.executable, "mono").is_err());
    fs::remove_file(f.folder.join("mono.lnk")).unwrap();
    assert!(update(&f.executable, "mono").is_err());
    assert_eq!(
        fs::read(&f.menu).unwrap(),
        package_link(b"packaged default")
    );
}
#[test]
fn rejects_bad_markers_and_still_updates_the_other_owned_link() {
    let f = Fixture::new();
    fs::write(f.folder.join("menu.path"), [255]).unwrap();
    assert!(update(&f.executable, "dish").is_err());
    assert_eq!(
        fs::read(&f.menu).unwrap(),
        package_link(b"packaged default")
    );
    assert_eq!(
        fs::read(&f.desktop).unwrap(),
        package_link(b"packaged dish")
    );
    fs::write(f.folder.join("menu.path"), [b'x', 0]).unwrap();
    assert!(update(&f.executable, "dish").is_err());
}
