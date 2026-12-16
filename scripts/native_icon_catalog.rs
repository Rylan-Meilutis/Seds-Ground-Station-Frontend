//! Compile the installed app's existing icon previews. A web app ships none of them.
use std::path::Path;

pub(super) fn compile(manifest: &Path, target: &str) {
    if target.starts_with("wasm32") {
        return;
    }
    let catalog = manifest.join("icons/app-icons.json");
    println!("cargo:rerun-if-changed={}", catalog.display());
    let input = std::fs::read_to_string(catalog).expect("read bundled app icon catalog");
    let entries: serde_json::Value = serde_json::from_str(&input).expect("valid app icon catalog");
    let mut source = String::from("pub(crate) static ICONS: &[Icon] = &[\n");
    for entry in entries["icons"].as_array().expect("catalog icons") {
        let id = entry["id"].as_str().expect("catalog icon id");
        assert!(id.bytes().all(|byte| byte.is_ascii_lowercase()));
        let names = ["en", "es", "fr"].map(|language| {
            entry["name"][language]
                .as_str()
                .expect("localized catalog name")
        });
        let preview = manifest.join("icons/app").join(id).join("preview.png");
        source.push_str(&format!(
            "Icon {{ id: {id:?}, names: {names:?}, preview: include_bytes!({preview:?}) }},\n"
        ));
    }
    source.push_str("];\n");
    let retired = entries["retired"]
        .as_array()
        .expect("retired icon ids")
        .iter()
        .map(|value| value.as_str().expect("retired icon id"))
        .collect::<Vec<_>>();
    source.push_str(&format!("static RETIRED: &[&str] = &{retired:?};\n"));
    let out_dir = std::env::var_os("OUT_DIR").expect("cargo output directory");
    super::write_if_changed(&Path::new(&out_dir).join("native_app_icons.rs"), &source)
        .expect("write compiled icon catalog");
}
