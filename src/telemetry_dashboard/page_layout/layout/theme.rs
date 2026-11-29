//! Theme presets and colours.
use super::*;

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, Default)]
pub struct BrandingConfig {
    pub app_name: Option<String>,
    pub dashboard_title: Option<String>,
    #[serde(default)]
    pub tab_labels: HashMap<String, String>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, Default)]
pub struct ThemePresetLabel {
    #[serde(default)]
    pub en: String,
    #[serde(default)]
    pub es: String,
    #[serde(default)]
    pub fr: String,
}

impl ThemePresetLabel {
    pub fn localized(&self, language: &str, fallback: &str) -> String {
        let candidate = match language {
            "es" if !self.es.trim().is_empty() => self.es.trim(),
            "fr" if !self.fr.trim().is_empty() => self.fr.trim(),
            _ if !self.en.trim().is_empty() => self.en.trim(),
            _ => fallback,
        };
        candidate.to_string()
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ThemePresetDefinition {
    pub id: String,
    #[serde(default)]
    pub label: ThemePresetLabel,
    #[serde(default)]
    pub theme: ThemeConfig,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, Default)]
pub struct ThemePresetCatalog {
    #[serde(default)]
    pub presets: Vec<ThemePresetDefinition>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ThemeConfig {
    #[serde(default = "default_app_background")]
    pub app_background: String,
    #[serde(default = "default_panel_background")]
    pub panel_background: String,
    #[serde(default = "default_panel_background_alt")]
    pub panel_background_alt: String,
    #[serde(default = "default_overlay_background")]
    pub overlay_background: String,
    #[serde(default = "default_border")]
    pub border: String,
    #[serde(default = "default_border_strong")]
    pub border_strong: String,
    #[serde(default = "default_border_soft")]
    pub border_soft: String,
    #[serde(default = "default_text_primary")]
    pub text_primary: String,
    #[serde(default = "default_text_secondary")]
    pub text_secondary: String,
    #[serde(default = "default_text_muted")]
    pub text_muted: String,
    #[serde(default = "default_text_soft")]
    pub text_soft: String,
    #[serde(default = "default_button_background")]
    pub button_background: String,
    #[serde(default = "default_button_border")]
    pub button_border: String,
    #[serde(default = "default_button_text")]
    pub button_text: String,
    #[serde(default = "default_tab_shell_background")]
    pub tab_shell_background: String,
    #[serde(default = "default_tab_shell_border")]
    pub tab_shell_border: String,
    #[serde(default = "default_info_accent")]
    pub info_accent: String,
    #[serde(default = "default_info_background")]
    pub info_background: String,
    #[serde(default = "default_info_text")]
    pub info_text: String,
    #[serde(default = "default_success_text")]
    pub success_text: String,
    #[serde(default = "default_warning_background")]
    pub warning_background: String,
    #[serde(default = "default_warning_border")]
    pub warning_border: String,
    #[serde(default = "default_warning_text")]
    pub warning_text: String,
    #[serde(default = "default_error_background")]
    pub error_background: String,
    #[serde(default = "default_error_border")]
    pub error_border: String,
    #[serde(default = "default_error_text")]
    pub error_text: String,
    #[serde(default = "default_notification_background")]
    pub notification_background: String,
    #[serde(default = "default_notification_border")]
    pub notification_border: String,
    #[serde(default = "default_notification_text")]
    pub notification_text: String,
    #[serde(default = "default_main_tab_accents")]
    pub main_tab_accents: HashMap<String, String>,
}

impl Default for ThemeConfig {
    fn default() -> Self {
        Self {
            app_background: default_app_background(),
            panel_background: default_panel_background(),
            panel_background_alt: default_panel_background_alt(),
            overlay_background: default_overlay_background(),
            border: default_border(),
            border_strong: default_border_strong(),
            border_soft: default_border_soft(),
            text_primary: default_text_primary(),
            text_secondary: default_text_secondary(),
            text_muted: default_text_muted(),
            text_soft: default_text_soft(),
            button_background: default_button_background(),
            button_border: default_button_border(),
            button_text: default_button_text(),
            tab_shell_background: default_tab_shell_background(),
            tab_shell_border: default_tab_shell_border(),
            info_accent: default_info_accent(),
            info_background: default_info_background(),
            info_text: default_info_text(),
            success_text: default_success_text(),
            warning_background: default_warning_background(),
            warning_border: default_warning_border(),
            warning_text: default_warning_text(),
            error_background: default_error_background(),
            error_border: default_error_border(),
            error_text: default_error_text(),
            notification_background: default_notification_background(),
            notification_border: default_notification_border(),
            notification_text: default_notification_text(),
            main_tab_accents: default_main_tab_accents(),
        }
    }
}

pub(super) fn default_app_background() -> String {
    "#030712".to_string()
}

pub(super) fn default_panel_background() -> String {
    "#0b1628".to_string()
}

pub(super) fn default_panel_background_alt() -> String {
    "#142033".to_string()
}

pub(super) fn default_overlay_background() -> String {
    "#030712ee".to_string()
}

pub(super) fn default_border() -> String {
    "#314156".to_string()
}

pub(super) fn default_border_strong() -> String {
    "#50627c".to_string()
}

pub(super) fn default_border_soft() -> String {
    "#1a2638".to_string()
}

pub(super) fn default_text_primary() -> String {
    "#edf3ff".to_string()
}

pub(super) fn default_text_secondary() -> String {
    "#d3def1".to_string()
}

pub(super) fn default_text_muted() -> String {
    "#9fb0c7".to_string()
}

pub(super) fn default_text_soft() -> String {
    "#7f94b2".to_string()
}

pub(super) fn default_button_background() -> String {
    "#162235".to_string()
}

pub(super) fn default_button_border() -> String {
    "#42536d".to_string()
}

pub(super) fn default_button_text() -> String {
    "#f3f7ff".to_string()
}

pub(super) fn default_tab_shell_background() -> String {
    "#08111dee".to_string()
}

pub(super) fn default_tab_shell_border() -> String {
    "#42536d".to_string()
}

pub(super) fn default_info_accent() -> String {
    "#7cc6ff".to_string()
}

pub(super) fn default_info_background() -> String {
    "#11233a".to_string()
}

pub(super) fn default_info_text() -> String {
    "#d8eeff".to_string()
}

pub(super) fn default_success_text() -> String {
    "#6ee7b7".to_string()
}

pub(super) fn default_warning_background() -> String {
    "#3a2a0f".to_string()
}

pub(super) fn default_warning_border() -> String {
    "#f4b860".to_string()
}

pub(super) fn default_warning_text() -> String {
    "#fde7b0".to_string()
}

pub(super) fn default_error_background() -> String {
    "#3a1620".to_string()
}

pub(super) fn default_error_border() -> String {
    "#f07c96".to_string()
}

pub(super) fn default_error_text() -> String {
    "#ffd1db".to_string()
}

pub(super) fn default_notification_background() -> String {
    "#102748".to_string()
}

pub(super) fn default_notification_border() -> String {
    "#4b8bff".to_string()
}

pub(super) fn default_notification_text() -> String {
    "#d9ebff".to_string()
}

pub(super) fn default_main_tab_accents() -> HashMap<String, String> {
    HashMap::from([
        ("state".to_string(), "#67c8ff".to_string()),
        ("connection-status".to_string(), "#3ccfdc".to_string()),
        ("detailed".to_string(), "#4ab4ff".to_string()),
        ("map".to_string(), "#58d68d".to_string()),
        ("actions".to_string(), "#b8a0ff".to_string()),
        ("firmware-update".to_string(), "#22d3ee".to_string()),
        ("calibration".to_string(), "#40d4c4".to_string()),
        ("mission".to_string(), "#ef4444".to_string()),
        ("vehicle".to_string(), "#38bdf8".to_string()),
        ("notifications".to_string(), "#63a4ff".to_string()),
        ("warnings".to_string(), "#f3c969".to_string()),
        ("errors".to_string(), "#ff8ca1".to_string()),
        ("data".to_string(), "#ff9b5c".to_string()),
        ("network-topology".to_string(), "#9f7cff".to_string()),
    ])
}
