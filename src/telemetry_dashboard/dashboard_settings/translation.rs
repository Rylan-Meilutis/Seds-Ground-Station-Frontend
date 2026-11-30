//! Localized copy, translations and data filter rows.
use super::*;

pub(crate) fn localized_copy(lang: &str, en: &str, es: &str, fr: &str) -> String {
    match lang {
        "es" => es.to_string(),
        "fr" => fr.to_string(),
        _ => en.to_string(),
    }
}

pub(crate) fn current_language() -> String {
    PREFERRED_LANGUAGE.read().clone()
}

pub(crate) fn set_preferred_language(code: &str) {
    let value = code.to_string();
    *PREFERRED_LANGUAGE.write() = value.clone();
    persist::set_string(LANGUAGE_STORAGE_KEY, &value);
}

pub(crate) fn translate_text(input: &str) -> String {
    let text = input.trim();
    if text.is_empty() {
        return input.to_string();
    }
    if let Some(value) = TRANSLATION_CATALOG.read().get(text) {
        return value.clone();
    }
    if let Some(value) = builtin_translation(&current_language(), text) {
        return value.to_string();
    }
    if let Ok(mut pending) = TRANSLATION_MISS_QUEUE.lock() {
        pending.insert(text.to_string());
    }
    input.to_string()
}

pub(in crate::telemetry_dashboard) fn builtin_translation(
    lang: &str,
    text: &str,
) -> Option<&'static str> {
    match lang {
        "es" => builtin_translation_es(text),
        "fr" => builtin_translation_fr(text),
        _ => None,
    }
}

pub(in crate::telemetry_dashboard) fn builtin_translation_es(text: &str) -> Option<&'static str> {
    Some(match text {
        "ABORT" => "ABORTAR",
        "Version" => "Versión",
        "Connect" => "Conectar",
        "Reload" => "Recargar",
        "Settings" => "Ajustes",
        "Sign in" => "Iniciar sesión",
        "Sign out" => "Cerrar sesión",
        "Menu" => "Menú",
        "Close menu" => "Cerrar menú",
        "Actions Disabled" => "Acciones Desactivadas",
        "Actions Enabled" => "Acciones Activadas",
        "Close" | "Dismiss" => "Cerrar",
        "State" => "Estado",
        "Current Flight State" => "Estado actual de vuelo",
        "Flight state" => "Estado de vuelo",
        "Fill Test" | "Fill test" => "Prueba de llenado",
        "Nitrogen Fill" | "Nitrogen fill" => "Llenado de nitrógeno",
        "Nitrous Fill" | "Nitrous fill" => "Llenado de nitroso",
        "Fill Metrics" => "Métricas de llenado",
        "Tank Pressure" => "Presión del tanque",
        "Ox Tank Pressure" | "Ox tank pressure" => "Presión del tanque de oxidante",
        "Mass (kg)" => "Masa (kg)",
        "Fill Percent" => "Porcentaje de llenado",
        "Pressure and Loadcell" => "Presión y celda de carga",
        "Target" => "Objetivo",
        "Target mass (kg)" => "Masa objetivo (kg)",
        "Target pressure (psi)" => "Presión objetivo (psi)",
        "Roll" => "Alabeo",
        "Pitch" => "Cabeceo",
        "Yaw" => "Guiñada",
        "Fullscreen" => "Pantalla completa",
        "Exit Fullscreen" => "Salir de pantalla completa",
        "Collapse" => "Colapsar",
        "Expand" => "Expandir",
        "Center on Me" => "Centrar en mí",
        "Auto Center On" => "Autocentrado activado",
        "Auto Center Off" => "Autocentrado desactivado",
        "User Up" => "Usuario arriba",
        "North Up" => "Norte arriba",
        "Rotate Left" => "Girar a la izquierda",
        "Rotate Right" => "Girar a la derecha",
        "Enable Compass" => "Activar brújula",
        "Distance" => "Distancia",
        "Board Status" => "Estado de placas",
        "Packet Age (ms)" => "Edad del paquete (ms)",
        "Zoom Out" => "Alejar",
        "Zoom In" => "Acercar",
        "Reset" => "Restablecer",
        "Pinch or drag to navigate" => "Pellizca o arrastra para navegar",
        "Actions" => "Acciones",
        "Flight Setup" => "Configuración de vuelo",
        "Fill targets" => "Objetivos de llenado",
        "Flight profile" => "Perfil de vuelo",
        "Apply to flight computer" => "Aplicar a la computadora de vuelo",
        "Save fill targets" => "Guardar objetivos de llenado",
        "Enable actions to edit fill targets." => {
            "Activa las acciones para editar los objetivos de llenado."
        }
        "Loading fill targets…" => "Cargando objetivos de llenado…",
        "Loading flight setup…" => "Cargando configuración de vuelo…",
        "Disable Actions is enabled. All action and flight-state buttons except Abort are disabled." => {
            "Desactivar acciones está activado. Todos los botones de acción y estado de vuelo excepto Abortar están desactivados."
        }
        "No actions are available for this user." => {
            "No hay acciones disponibles para este usuario."
        }
        "Nitrogen hold check passed. Pressure and loadcell are stable." => {
            "La verificación de retención de nitrógeno pasó. La presión y la celda de carga están estables."
        }
        "User location unavailable. Native GPS has not provided coordinates yet." => {
            "Ubicación de usuario no disponible. El GPS nativo aún no ha proporcionado coordenadas."
        }
        "Compass unavailable. Orientation permission was denied or has not initialized." => {
            "Brújula no disponible. El permiso de orientación fue denegado o aún no se inicializó."
        }
        "Topology graph is running in testing-mode simulation." => {
            "El grafo de topología está ejecutándose en simulación de modo de prueba."
        }
        "Topology graph is built from Ground Station topology and live node/link status." => {
            "El grafo de topología se construye desde la topología de Ground Station y el estado en vivo de nodos/enlaces."
        }
        "Router graph is running in testing-mode simulation." => {
            "El grafo del router está ejecutándose en simulación de modo de prueba."
        }
        "Router graph is built from the Ground Station SEDSprintf topology and live board/link status." => {
            "El grafo del router se construye desde la topología SEDSprintf de Ground Station y el estado en vivo de placas/enlaces."
        }
        _ => return None,
    })
}

pub(in crate::telemetry_dashboard) fn builtin_translation_fr(text: &str) -> Option<&'static str> {
    Some(match text {
        "State" => "État",
        "Current Flight State" => "État de vol actuel",
        "Flight state" => "État de vol",
        "Fill Metrics" => "Métriques de remplissage",
        "Tank Pressure" => "Pression du réservoir",
        "Ox Tank Pressure" | "Ox tank pressure" => "Pression du réservoir d'oxydant",
        "Mass (kg)" => "Masse (kg)",
        "Fill Percent" => "Pourcentage de remplissage",
        "Pressure and Loadcell" => "Pression et cellule de charge",
        "Target" => "Cible",
        "Target mass (kg)" => "Masse cible (kg)",
        "Target pressure (psi)" => "Pression cible (psi)",
        "Fullscreen" => "Plein écran",
        "Exit Fullscreen" => "Quitter le plein écran",
        "Center on Me" => "Me centrer",
        "Auto Center On" => "Centrage auto activé",
        "Auto Center Off" => "Centrage auto désactivé",
        "User Up" => "Utilisateur en haut",
        "North Up" => "Nord en haut",
        "Rotate Left" => "Tourner à gauche",
        "Rotate Right" => "Tourner à droite",
        "Close" | "Dismiss" => "Fermer",
        _ => return None,
    })
}

pub(in crate::telemetry_dashboard) fn drain_translation_misses(
    limit: usize,
    catalog: &HashMap<String, String>,
) -> Vec<String> {
    let Ok(mut pending) = TRANSLATION_MISS_QUEUE.lock() else {
        return Vec::new();
    };
    let mut batch = Vec::new();
    let keys: Vec<String> = pending.iter().cloned().collect();
    for key in keys {
        if batch.len() >= limit {
            break;
        }
        if catalog.contains_key(&key) {
            pending.remove(&key);
            continue;
        }
        pending.remove(&key);
        batch.push(key);
    }
    batch
}

pub(in crate::telemetry_dashboard) fn merge_translation_map(items: HashMap<String, String>) {
    if items.is_empty() {
        return;
    }
    let mut next = TRANSLATION_CATALOG.read().clone();
    for (key, value) in items {
        if !key.trim().is_empty() && !value.trim().is_empty() {
            next.insert(key, value);
        }
    }
    *TRANSLATION_CATALOG.write() = next;
}

pub(in crate::telemetry_dashboard) fn localized_theme(
    base: &layout::ThemeConfig,
    preset: &str,
) -> layout::ThemeConfig {
    if preset == "backend" || preset == "layout" {
        return normalize_theme_for_contrast(base);
    }
    builtin_theme_presets()
        .iter()
        .find(|definition| definition.id == preset)
        .map(|definition| normalize_theme_for_contrast(&definition.theme))
        .unwrap_or_else(|| normalize_theme_for_contrast(&layout::ThemeConfig::default()))
}

pub(in crate::telemetry_dashboard) fn data_display_filter_kind_name(
    filter: Option<&layout::DataDisplayFilter>,
) -> String {
    match filter.map(|filter| (&filter.kind, filter.enabled)) {
        Some((layout::DataDisplayFilterKind::TimeAverage, true)) => "time_average",
        Some((layout::DataDisplayFilterKind::LowPass, true)) => "low_pass",
        Some((layout::DataDisplayFilterKind::HighPass, true)) => "high_pass",
        Some((layout::DataDisplayFilterKind::ExponentialAverage, true)) => "exponential_average",
        Some((layout::DataDisplayFilterKind::Median, true)) => "median",
        Some((layout::DataDisplayFilterKind::MinMax, true)) => "min_max",
        Some((layout::DataDisplayFilterKind::Deadband, true)) => "deadband",
        Some((layout::DataDisplayFilterKind::RateLimit, true)) => "rate_limit",
        _ => "raw",
    }
    .to_string()
}

pub(in crate::telemetry_dashboard) fn data_filter_settings_rows(
    layout: Option<&LayoutConfig>,
) -> Vec<DataFilterSettingsRow> {
    layout.map_or_else(Vec::new, |layout| data_filter_rows_for(&layout.data_tab))
}

/// One Settings → Client → Data row per data group, with the station's
/// filter for it: the tab's, else one its views (subtabs) all share, else
/// "mixed" when they differ (each view keeps its own), else the layout default.
pub(in crate::telemetry_dashboard) fn data_filter_rows_for(
    data_tab: &layout::DataTabLayout,
) -> Vec<DataFilterSettingsRow> {
    let default_filter = data_tab.default_display_filter.as_ref();
    let spec = |filter: Option<&layout::DataDisplayFilter>| {
        filter.and_then(crate::telemetry_dashboard::display_filter::FilterSpec::from_layout)
    };
    data_tab
        .tabs
        .iter()
        .map(|tab| {
            let subtab_filters = tab
                .subtabs
                .iter()
                .flatten()
                .map(|sub| sub.display_filter.as_ref().or(default_filter))
                .collect::<Vec<_>>();
            let mixed = tab.display_filter.is_none()
                && subtab_filters
                    .windows(2)
                    .any(|pair| spec(pair[0]) != spec(pair[1]));
            let filter = tab
                .display_filter
                .as_ref()
                .or_else(|| subtab_filters.first().copied().flatten())
                .or(default_filter);
            let filter = if mixed { None } else { filter };
            DataFilterSettingsRow {
                id: tab.id.clone(),
                label: tab.label.clone(),
                backend_default: if mixed {
                    super::super::settings::data_filter_settings::MIXED.to_string()
                } else {
                    data_display_filter_kind_name(filter)
                },
                backend_window_ms: filter.and_then(|filter| filter.window_ms),
                backend_cutoff_hz: filter.and_then(|filter| filter.cutoff_hz),
                backend_alpha: filter.and_then(|filter| filter.alpha),
                backend_deadband: filter.and_then(|filter| filter.deadband),
                backend_max_rate_per_sec: filter.and_then(|filter| filter.max_rate_per_sec),
            }
        })
        .collect()
}
