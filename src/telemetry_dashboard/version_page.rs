use super::prelude::*;
use once_cell::sync::Lazy;

const FRONTEND_CARGO_TOML: &str = include_str!("../../Cargo.toml");
const DIOXUS_TOML: &str = include_str!("../../Dioxus.toml");
const WORKSPACE_CARGO_LOCK: &str = include_str!("../../Cargo.lock");
const CONTRIBUTORS_MD: &str = include_str!("../../CONTRIBUTORS.md");

static VERSION_INFO: Lazy<VersionInfo> = Lazy::new(VersionInfo::load);

/// One entry of the station's `GET /api/credits` (map data and station-side software).
#[derive(Clone, Debug, PartialEq, serde::Deserialize)]
pub(crate) struct StationCredit {
    #[serde(default)]
    pub id: String,
    #[serde(default)]
    pub kind: String,
    pub name: String,
    pub text: String,
    #[serde(default)]
    pub url: Option<String>,
    #[serde(default)]
    pub license: Option<String>,
}

/// `GET /api/credits`: rendered as given; the app holds no source names of its own.
#[derive(Clone, Debug, Default, PartialEq, serde::Deserialize)]
pub(crate) struct StationCredits {
    #[serde(default)]
    pub credits: Vec<StationCredit>,
}

impl StationCredits {
    /// Map data first, then software, each in the station's order.
    pub(crate) fn ordered(&self) -> Vec<&StationCredit> {
        let mut list: Vec<&StationCredit> = self
            .credits
            .iter()
            .filter(|c| !c.name.trim().is_empty() && !c.text.trim().is_empty())
            .collect();
        list.sort_by_key(|c| c.kind != "map_data");
        list
    }
}

/// Only http(s) links are offered.
fn safe_url(url: &Option<String>) -> Option<String> {
    url.as_ref()
        .filter(|u| u.starts_with("https://") || u.starts_with("http://"))
        .cloned()
}

struct VersionInfo {
    app_version: String,
    #[cfg(not(target_arch = "wasm32"))]
    build_number: String,
    #[cfg(not(target_arch = "wasm32"))]
    target_os: &'static str,
    #[cfg(not(target_arch = "wasm32"))]
    target_arch: &'static str,
    critical_packages: Vec<(&'static str, String)>,
    contributors: Vec<String>,
}

impl VersionInfo {
    fn load() -> Self {
        Self {
            app_version: parse_toml_value(FRONTEND_CARGO_TOML, "package", "version")
                .unwrap_or_else(|| env!("CARGO_PKG_VERSION").to_string()),
            #[cfg(not(target_arch = "wasm32"))]
            build_number: parse_toml_value(DIOXUS_TOML, "application", "build")
                .unwrap_or_else(|| "unknown".to_string()),
            #[cfg(not(target_arch = "wasm32"))]
            target_os: std::env::consts::OS,
            #[cfg(not(target_arch = "wasm32"))]
            target_arch: std::env::consts::ARCH,
            critical_packages: critical_packages(),
            contributors: parse_contributors(),
        }
    }
}

/// This app's version and build number, as the Version page shows them
/// (the watch companion compares them with the watch app's).
#[cfg_attr(target_arch = "wasm32", allow(dead_code))]
pub(crate) fn app_version_and_build() -> (String, String) {
    (
        parse_toml_value(FRONTEND_CARGO_TOML, "package", "version")
            .unwrap_or_else(|| env!("CARGO_PKG_VERSION").to_string()),
        parse_toml_value(DIOXUS_TOML, "application", "build")
            .unwrap_or_else(|| "unknown".to_string()),
    )
}

fn parse_toml_value(text: &str, section: &str, key: &str) -> Option<String> {
    let mut in_section = false;
    for raw_line in text.lines() {
        let line = raw_line.trim();
        if line.is_empty() || line.starts_with('#') {
            continue;
        }
        if line.starts_with('[') && line.ends_with(']') {
            in_section = line == format!("[{section}]");
            continue;
        }
        if !in_section {
            continue;
        }
        if let Some(rest) = line.strip_prefix(&format!("{key} =")) {
            return Some(rest.trim().trim_matches('"').to_string());
        }
    }
    None
}

fn parse_lock_version(package_name: &str) -> Option<String> {
    for chunk in WORKSPACE_CARGO_LOCK.split("[[package]]") {
        let mut found_name = false;
        let mut version = None::<String>;
        for raw_line in chunk.lines() {
            let line = raw_line.trim();
            if let Some(name) = line.strip_prefix("name = ") {
                found_name = name.trim().trim_matches('"') == package_name;
            } else if let Some(v) = line.strip_prefix("version = ") {
                version = Some(v.trim().trim_matches('"').to_string());
            }
        }
        if found_name {
            return version;
        }
    }
    None
}

fn critical_packages() -> Vec<(&'static str, String)> {
    let mut packages = vec![("dioxus", "Dioxus UI")];
    #[cfg(target_arch = "wasm32")]
    {
        packages.extend([
            ("gloo-net", "gloo-net"),
            ("web-sys", "web-sys"),
            ("wasm-bindgen", "wasm-bindgen"),
        ]);
    }
    #[cfg(not(target_arch = "wasm32"))]
    {
        packages.extend([
            ("dioxus-desktop", "Dioxus Desktop"),
            ("tokio", "Tokio"),
            ("reqwest", "Reqwest"),
            ("tokio-tungstenite", "Tokio Tungstenite"),
            ("native-tls", "native-tls"),
            ("wry", "Wry"),
            ("axum", "Axum"),
        ]);
    }
    packages
        .into_iter()
        .filter_map(|(crate_name, label)| parse_lock_version(crate_name).map(|v| (label, v)))
        .collect()
}

fn parse_contributors() -> Vec<String> {
    CONTRIBUTORS_MD
        .lines()
        .map(str::trim)
        .filter(|line| !line.is_empty() && !line.starts_with('#'))
        .map(|line| {
            line.trim_start_matches("- ")
                .trim_start_matches("* ")
                .trim_start_matches(|c: char| c.is_ascii_digit() || c == '.' || c.is_whitespace())
                .trim()
                .to_string()
        })
        .filter(|line| !line.is_empty())
        .collect()
}

/// The About page's offline map rows: what the station has cached around its checked point.
fn offline_map_rows(status: &super::map_3d::TerrainStatus) -> Vec<(&'static str, String)> {
    let (dem, imagery) = status.coverage_percent();
    let km = status.check.radius_m / 1000.0;
    let mut rows = vec![
        ("Terrain (DEM)", format!("{dem} % within {km:.0} km")),
        ("Imagery", format!("{imagery} % within {km:.0} km")),
    ];
    if status.buildings.available {
        rows.push((
            "3D buildings",
            format!("{} cached", status.buildings.buildings),
        ));
    }
    if let Some(hint) = status
        .download_hint
        .as_ref()
        .filter(|h| !h.trim().is_empty())
    {
        rows.push(("Download", hint.clone()));
    }
    rows
}

#[component]
pub fn VersionTab(theme: ThemeConfig) -> Element {
    let info = &*VERSION_INFO;
    let mut station_credits = use_signal(|| None::<StationCredits>);
    let mut offline_map = use_signal(|| None::<super::map_3d::TerrainStatus>);
    use_future(move || async move {
        if let Ok(credits) = super::http_get_json::<StationCredits>("/api/credits").await {
            station_credits.set(Some(credits));
        }
    });
    use_future(move || async move {
        if let Ok(status) =
            super::http_get_json::<super::map_3d::TerrainStatus>("/api/terrain/status").await
        {
            offline_map.set(Some(status));
        }
    });
    let build_rows = vec![("Version", info.app_version.clone())];
    #[cfg(not(target_arch = "wasm32"))]
    let build_rows = {
        let mut rows = build_rows;
        rows.push(("Build", info.build_number.clone()));
        rows.push((
            "Platform",
            format!("{} / {}", info.target_os, info.target_arch),
        ));
        rows
    };
    let mut runtime_rows = vec![
        ("Runtime", "Rust + Dioxus".to_string()),
        ("Map Engine", "MapLibre GL JS".to_string()),
    ];
    #[cfg(target_arch = "wasm32")]
    {
        runtime_rows.push(("Packaging", "Web".to_string()));
    }
    #[cfg(not(target_arch = "wasm32"))]
    {
        runtime_rows.push(("Packaging", "Dioxus".to_string()));
    }

    rsx! {
        div { style: "min-width:0; padding:16px var(--gs26-version-inset,16px); overflow:visible; overflow-wrap:anywhere; font-family:var(--gs-font); color:{theme.text_primary};",
            h2 { style: "margin:0 0 14px 0; color:{theme.text_primary};", "Version" }

            div { style: "display:grid; grid-template-columns:repeat(auto-fit, minmax(min(260px, 100%), 1fr)); gap:12px;",
                SectionCard {
                    theme: theme.clone(),
                    title: "Runtime",
                    rows: runtime_rows,
                }
                SectionCard {
                    theme: theme.clone(),
                    title: "Build",
                    rows: build_rows,
                }
                if !info.contributors.is_empty() {
                    SectionCard {
                        theme: theme.clone(),
                        title: "Contributors",
                        rows: info.contributors.iter().map(|name| ("Contributor", name.clone())).collect(),
                    }
                }
            }

            div { style: "margin-top:12px; padding:14px var(--gs26-version-inset,14px); border:1px solid {theme.border}; border-radius:14px; background:{theme.panel_background};",
                div { style: "font-size:14px; color:{theme.text_muted}; margin-bottom:10px;", "Critical Package Info" }
                div { style: "display:grid; grid-template-columns:repeat(auto-fit, minmax(min(220px, 100%), 1fr)); gap:10px;",
                    for (name, version) in info.critical_packages.iter() {
                        div { style: "padding:10px var(--gs26-version-inset,12px); border:1px solid {theme.border_soft}; border-radius:10px; background:{theme.panel_background_alt};",
                            div { style: "font-size:12px; color:{theme.text_muted}; text-transform:uppercase; letter-spacing:0.05em;", "{name}" }
                            div { style: "margin-top:4px; font-size:15px; color:{theme.text_primary}; font-weight:700;", "{version}" }
                        }
                    }
                }
            }

            // The station's offline map data around its checked point (diagnostics; never on the map).
            if let Some(rows) = offline_map.read().as_ref().map(offline_map_rows) {
                div { class: "gs26-offline-map-status", style: "margin-top:12px;",
                    SectionCard { theme: theme.clone(), title: "Offline map data on the ground station", rows }
                }
            }

            // Credits the connected ground station supplies (map imagery, terrain, buildings and
            // its own libraries), separate from the app's own packages above.
            if let Some(credits) = station_credits.read().as_ref().filter(|c| !c.ordered().is_empty()) {
                div { class: "gs26-station-credits", style: "margin-top:12px; padding:14px var(--gs26-version-inset,14px); border:1px solid {theme.border}; border-radius:14px; background:{theme.panel_background};",
                    div { style: "font-size:14px; color:{theme.text_muted}; margin-bottom:10px;", "Credits supplied by the ground station" }
                    div { role: "list", style: "display:grid; grid-template-columns:repeat(auto-fit, minmax(min(240px, 100%), 1fr)); gap:10px;",
                        for credit in credits.ordered() {
                            div { role: "listitem", key: "{credit.id}{credit.name}", "data-credit": "{credit.id}",
                                style: "padding:10px var(--gs26-version-inset,12px); border:1px solid {theme.border_soft}; border-radius:10px; background:{theme.panel_background_alt}; min-width:0;",
                                div { style: "font-size:12px; color:{theme.text_muted}; text-transform:uppercase; letter-spacing:0.05em;", "{credit.name}" }
                                div { style: "margin-top:4px; font-size:14px; color:{theme.text_primary}; word-break:break-word;", "{credit.text}" }
                                if let Some(license) = credit.license.as_ref() {
                                    div { style: "margin-top:4px; font-size:12px; color:{theme.text_muted}; word-break:break-word;", "{license}" }
                                }
                                if let Some(url) = safe_url(&credit.url) {
                                    a { href: "{url}", target: "_blank", rel: "noopener noreferrer", style: "display:inline-block; margin-top:4px; font-size:12px; color:{theme.text_muted}; word-break:break-all;", "{url}" }
                                }
                            }
                        }
                    }
                }
            }
        }
    }
}

#[component]
fn SectionCard(
    theme: ThemeConfig,
    title: &'static str,
    rows: Vec<(&'static str, String)>,
) -> Element {
    rsx! {
        div { style: "padding:14px var(--gs26-version-inset,14px); border:1px solid {theme.border}; border-radius:14px; background:{theme.panel_background}; font-family:var(--gs-font); color:{theme.text_primary};",
            div { style: "font-size:14px; color:{theme.text_muted}; margin-bottom:10px;", "{title}" }
            div { style: "display:flex; flex-direction:column; gap:10px;",
                for (label, value) in rows {
                    div { style: "padding:10px var(--gs26-version-inset,12px); border:1px solid {theme.border_soft}; border-radius:10px; background:{theme.panel_background_alt};",
                        div { style: "font-size:12px; color:{theme.text_muted}; text-transform:uppercase; letter-spacing:0.05em;", "{label}" }
                        div { style: "margin-top:4px; font-size:15px; color:{theme.text_primary}; font-weight:700; word-break:break-word;", "{value}" }
                    }
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn offline_map_coverage_is_listed_on_the_about_page() {
        let status: super::super::map_3d::TerrainStatus = serde_json::from_value(serde_json::json!({
            "dem": {"available": true}, "imagery": {"available": true},
            "check": {"lat_deg": 31.758, "lon_deg": -102.046, "radius_m": 6000.0,
                "dem": [{"z": 12, "present": 6, "checked": 6}], "imagery": [{"z": 17, "present": 128, "checked": 256}]},
            "buildings": {"available": true, "buildings": 100897},
            "download_hint": "python3 download_map.py downloads imagery, the DEM and 3D buildings"
        }))
        .unwrap();
        let rows = offline_map_rows(&status);
        assert_eq!(rows[0], ("Terrain (DEM)", "100 % within 6 km".to_string()));
        assert_eq!(rows[1], ("Imagery", "50 % within 6 km".to_string()));
        assert_eq!(rows[2], ("3D buildings", "100897 cached".to_string()));
        assert!(rows[3].1.starts_with("python3 download_map.py"));
        let empty: super::super::map_3d::TerrainStatus =
            crate::backend_contract::decode("terrain/status-empty");
        let rows = offline_map_rows(&empty);
        assert_eq!(rows[0].1, "0 % within 1 km");
        assert_eq!(
            rows.iter().map(|r| r.0).collect::<Vec<_>>(),
            ["Terrain (DEM)", "Imagery", "Download"],
            "no buildings row without buildings"
        );
    }

    #[test]
    fn station_credits_decode_and_list_map_data_first() {
        let credits: StationCredits = crate::backend_contract::decode("credits/station");
        let ordered = credits.ordered();
        assert!(ordered.len() >= 3);
        assert!(ordered.iter().take(3).all(|c| c.kind == "map_data"));
        assert!(
            ordered
                .iter()
                .any(|c| c.text.contains("OpenStreetMap contributors"))
        );
        assert!(ordered.iter().all(|c| safe_url(&c.url).is_some()));
        assert_eq!(safe_url(&Some("javascript:alert(1)".into())), None);
        let empty: StationCredits =
            serde_json::from_str(r#"{"credits":[{"name":" ","text":"x"}]}"#).unwrap();
        assert!(empty.ordered().is_empty());
    }
}
