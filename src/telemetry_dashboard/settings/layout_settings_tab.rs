use super::{js_eval, layout::ThemeConfig, localized_copy, persist, set_preferred_language};
use crate::debug_log;
use dioxus::prelude::*;
use dioxus_signals::Signal;
use std::collections::HashMap;

pub use super::data_filter_settings::DataFilterSettingsRow;

const SETTINGS_LIST_CSS: &str = r#"
/* Grouped rows, as in the phone's own Settings: one rounded group, rows split by a hairline. */
.gs26-settings-sections{display:flex;flex-direction:column;gap:0;margin:0 0 12px;border:1px solid var(--gs-control-border,var(--gs-line));border-radius:12px;overflow:hidden}
.gs26-settings .gs26-settings-sections button{display:flex!important;align-items:center;gap:12px;width:100%;height:auto!important;min-height:52px!important;padding:6px 12px!important;text-align:left;border:0!important;border-radius:0!important;margin:0!important}
.gs26-settings .gs26-settings-sections button+button{border-top:1px solid var(--gs-control-border,var(--gs-line))!important}
.gs26-settings-sections .gs26-settings-section-text small{font-size:var(--gs-text-sm,13px);color:var(--gs-text-muted)}
.gs26-settings-sections svg{width:22px;height:22px;flex:none;fill:none;stroke:currentColor;stroke-width:1.5;stroke-linecap:round;stroke-linejoin:round;opacity:.85}
.gs26-settings-section-text{display:flex;flex-direction:column;gap:2px;flex:1;min-width:0}
.gs26-settings-section-text b{font-size:15px}
.gs26-settings-section-text small{font-size:12px;font-weight:400;color:var(--gs26-text-muted,#94a3b8);overflow:hidden;text-overflow:ellipsis;white-space:nowrap}
.gs26-settings :is(.gs26-settings-scope,.gs26-settings-layout > div,.gs26-dashboard-view-settings > div) > button:not(.gs26-info-button){height:auto!important;max-width:100%;white-space:normal;line-height:1.5!important}
.gs26-settings .gs26-settings-sections button[data-settings-tab]{flex-wrap:wrap}
.gs26-settings .gs26-settings-sections button[data-station-section]{min-width:0;max-width:100%;white-space:normal;line-height:1.5!important}
.gs26-settings-sections .gs26-settings-section-text{flex-basis:min-content;min-width:0;max-width:100%;overflow-wrap:break-word;white-space:normal}
.gs26-settings-sections .gs26-settings-section-text :is(b,small){white-space:normal;overflow:visible;text-overflow:clip;line-height:1.5}
.gs26-settings .gs26-station-choice button{height:auto!important;min-height:44px!important;max-width:100%;white-space:normal;line-height:1.25!important}
.gs26-settings-about{container-type:inline-size;min-width:0}
@container(max-width:340px){.gs26-settings-about > div{--gs26-version-inset:2px}}
/* Reclaim nested insets inside the scroll viewport, keeping the full card visible. */
@media(max-width:390px){
  .gs26-settings-dialog:has(:is(.gs26-settings-sections,[data-testid="account-settings"],.gs26-settings-appearance,.gs26-settings-layout)){padding-inline:var(--gs-space-2)!important}
  .gs26-settings:has(:is(.gs26-settings-sections,[data-testid="account-settings"],.gs26-settings-appearance,.gs26-settings-layout)){padding-inline:var(--gs-space-1)!important}
  .gs26-settings .gs26-settings-sections button{flex-wrap:nowrap;gap:var(--gs-space-1);padding-inline:var(--gs-space-1)!important}
  .gs26-settings :is([data-testid="account-settings"],.gs26-settings-appearance){padding-inline:var(--gs-space-1)!important}
}
.gs26-settings-chevron{font-size:22px;color:var(--gs26-text-muted,#94a3b8)}
/* The list (Client): small muted group headings, thin dividers between
   groups, single-line rows; a caret expands a row's parts in place. */
.gs26-settings-nav{display:flex;flex-direction:column;margin:0 0 8px}
.gs26-settings-group{display:flex;flex-direction:column;padding:4px 0}
.gs26-settings-group+.gs26-settings-group{border-top:1px solid var(--gs-control-border,var(--gs-line));margin-top:4px;padding-top:8px}
.gs26-settings-group-title{margin:4px 8px 2px;font:600 var(--gs-text-sm,13px)/1.4 var(--gs-font);color:var(--gs-text-muted)}
.gs26-settings-row{display:flex;align-items:center;min-width:0;border-radius:8px}
.gs26-settings .gs26-settings-row-open{flex:1 1 auto;display:flex!important;align-items:center;gap:10px;min-width:0;width:auto;min-height:44px;height:auto!important;margin:0;padding:6px 8px!important;border:0!important;border-radius:8px!important;background:transparent!important;color:inherit;text-align:left;font-weight:500!important;white-space:normal}
.gs26-settings .gs26-settings-row-open>span{min-width:0;overflow-wrap:anywhere;hyphens:auto}
.gs26-settings .gs26-settings-row-open:hover{background:var(--gs-control-bg,var(--gs-surface-2))!important}
.gs26-settings .gs26-settings-row-open[aria-current=page]{background:var(--gs-control-bg,var(--gs-surface-2))!important;box-shadow:inset 3px 0 0 var(--gs-accent,currentColor)}
.gs26-settings-row svg{width:20px;height:20px;flex:none;fill:none;stroke:currentColor;stroke-width:1.5;stroke-linecap:round;stroke-linejoin:round;opacity:.85}
.gs26-settings .gs26-settings-row-caret{flex:none;width:44px;min-height:44px;height:auto!important;margin:0;padding:0!important;border:0!important;background:transparent!important;color:var(--gs-text-muted)}
.gs26-settings-row-caret svg{transition:transform .15s}
.gs26-settings-row-caret[aria-expanded=true] svg{transform:rotate(180deg)}
.gs26-settings-row .gs26-settings-chevron{flex:none;width:44px;text-align:center}
.gs26-settings[data-wide=true] .gs26-settings-row .gs26-settings-chevron{visibility:hidden}
.gs26-settings-subitems{list-style:none;margin:0 0 4px;padding:0 0 0 38px}
.gs26-settings .gs26-settings-subitems button{width:100%;min-height:36px;height:auto!important;margin:0;padding:4px 8px!important;border:0!important;border-radius:6px!important;background:transparent!important;color:var(--gs-text-muted);text-align:left;font-weight:500!important;font-size:var(--gs-text-sm,13px)!important;white-space:normal}
.gs26-settings .gs26-settings-subitems button:hover{color:inherit;background:var(--gs-control-bg,var(--gs-surface-2))!important}
/* Wide: the list on the left, the open page on the right. */
.gs26-settings[data-wide=true]{display:grid;grid-template-columns:auto minmax(0,1fr);column-gap:24px;align-items:start}
.gs26-settings[data-wide=true]>*{grid-column:1/-1}
.gs26-settings[data-wide=true]>.gs26-settings-sidebar{grid-column:1;min-width:220px;max-width:min(360px,40vw);position:sticky;top:56px}
.gs26-settings-empty{margin:var(--gs-space-3) 0;color:var(--gs-text-muted);font-size:var(--gs-text-sm,13px)}
.gs26-settings[data-wide=true]>.gs26-settings-page{grid-column:2;min-width:0}
.gs26-settings-page{display:flex;flex-direction:column;gap:12px;min-width:0}
"#;

#[component]
pub fn SettingsPage(
    distance_units_metric: Signal<bool>,
    map_header_distance_visible: Signal<bool>,
    map_header_altitude_visible: Signal<bool>,
    user_location_manual: Signal<bool>,
    manual_user_lat: Signal<String>,
    manual_user_lon: Signal<String>,
    user_heading_manual: Signal<bool>,
    manual_user_heading: Signal<String>,
    theme_preset: Signal<String>,
    language_code: Signal<String>,
    clock_24h: Signal<bool>,
    network_flow_animation_enabled: Signal<bool>,
    remote_alert_acks_enabled: Signal<bool>,
    network_topology_vertical: Signal<bool>,
    state_chart_labels_vertical: Signal<bool>,
    chart_interpolated_gap_ms: Signal<u64>,
    data_filter_rows: Vec<DataFilterSettingsRow>,
    data_filter_overrides: Signal<HashMap<String, String>>,
    telemetry_retention_ms: Signal<u64>,
    telemetry_view_window_ms: Signal<u64>,
    data_cache_enabled: Signal<bool>,
    map_tile_cache_enabled: Signal<bool>,
    cache_budget_mb: Signal<u32>,
    map_prefetch_enabled: Signal<bool>,
    map_prefetch_user_radius_m: Signal<u32>,
    map_prefetch_rocket_radius_m: Signal<u32>,
    calibration_capture_sample_count: Signal<usize>,
    streamer_mode: Signal<bool>,
    ground_station_view: Signal<bool>,
    storage_breakdown: Vec<(String, String)>,
    measured_cache_bytes: u64,
    theme: ThemeConfig,
    /// The station's own theme, for the "Ground Station theme" preview
    /// (None: the app's built-in default stands in, as when it is applied).
    #[props(default)]
    station_theme: Option<ThemeConfig>,
    #[props(default)] station_chooser: Option<Element>,
    on_clear_data_cache: EventHandler<()>,
    on_clear_current_data: EventHandler<()>,
    on_clear_data_and_map_cache: EventHandler<()>,
    on_clear_all_caches: EventHandler<()>,
    on_prefetch_map_tiles: EventHandler<()>,
    on_reset_app_data: EventHandler<()>,
    /// Open the layout editor on a target (Settings → Layout).
    #[props(default)]
    on_open_layout_editor: EventHandler<String>,
    #[props(default)] on_reset_layout: EventHandler<()>,
    #[props(default)] title: Option<String>,
    #[props(default)] station_settings: Option<Element>,
    /// Closes Settings from its header (the header's Close button).
    #[props(default)]
    on_close: Option<EventHandler<()>>,
) -> Element {
    let _access = crate::app::session_view::use_access_stamp();
    let settings_scope = &super::settings_navigation::SCOPE;
    let mut maintenance_status = use_signal(String::new);
    let mut confirm_reset = use_signal(|| false);
    // Empty: the section list. Otherwise the open section. In memory only
    // (settings_navigation): a deliberate close or a new start opens the root.
    let can_choose_station = !cfg!(target_arch = "wasm32") && station_chooser.is_some();
    let mut active_settings_tab = super::settings_navigation::CLIENT_SECTION.signal();
    // The root's Sign in opens Account with its form already open.
    let mut sign_in_from_root = use_signal(|| false);
    let can_sign_in =
        use_hook(try_consume_context::<crate::app::session_view::SessionView>).is_some();
    // Watch settings: signed-in users of the native phone apps whose watch
    // has the companion app only. Leave the tab if eligibility goes away.
    let watch_settings_available = super::watch_companion::use_watch_settings_available();
    use_effect(move || {
        if !*watch_settings_available.read() && active_settings_tab.peek().as_str() == "watch" {
            active_settings_tab.set(String::new());
        }
    });
    let show_watch_settings = *watch_settings_available.read();
    let language = language_code.read().clone();
    let title = title
        .filter(|value| !value.trim().is_empty())
        .unwrap_or_else(|| localized_copy(&language, "Settings", "Ajustes", "Parametres"));
    let metric_enabled = *distance_units_metric.read();
    let map_header_distance_visible_value = *map_header_distance_visible.read();
    let map_header_altitude_visible_value = *map_header_altitude_visible.read();
    let user_location_manual_value = *user_location_manual.read();
    let manual_user_lat_value = manual_user_lat.read().clone();
    let manual_user_lon_value = manual_user_lon.read().clone();
    let user_heading_manual_value = *user_heading_manual.read();
    let manual_user_heading_value = manual_user_heading.read().clone();
    let selected_theme = theme_preset.read().clone();
    let selected_language = language_code.read().clone();
    let clock_24h_enabled = *clock_24h.read();
    let flow_animation_enabled = *network_flow_animation_enabled.read();
    let remote_alert_acks_enabled_value = *remote_alert_acks_enabled.read();
    let topology_vertical_enabled = *network_topology_vertical.read();
    let state_chart_labels_vertical_enabled = *state_chart_labels_vertical.read();
    let chart_interpolated_gap_ms_value = (*chart_interpolated_gap_ms.read()).clamp(0, 60_000);
    let data_cache_enabled_value = *data_cache_enabled.read();
    let map_tile_cache_enabled_value = *map_tile_cache_enabled.read();
    let cache_budget_mb_value = (*cache_budget_mb.read()).clamp(1, 100_000);
    let cache_budget_bytes = (cache_budget_mb_value as u64).saturating_mul(1024 * 1024);
    let map_prefetch_enabled_value = *map_prefetch_enabled.read();
    let map_prefetch_user_radius_m_value = *map_prefetch_user_radius_m.read();
    let map_prefetch_rocket_radius_m_value = *map_prefetch_rocket_radius_m.read();
    let calibration_capture_sample_count_value = *calibration_capture_sample_count.read();
    let streamer_mode_enabled = *streamer_mode.read();
    let radius_unit_label = if metric_enabled { "m" } else { "ft" };
    let radius_min_display = if metric_enabled { 100 } else { 328 };
    let radius_max_display = if metric_enabled { 20_000 } else { 65_617 };
    let radius_step_display = 100;
    let radius_to_display = |meters: u32| -> u32 {
        if metric_enabled {
            meters
        } else {
            ((meters as f64) * 3.280_839_895)
                .round()
                .clamp(328.0, 65_617.0) as u32
        }
    };
    let map_prefetch_user_radius_value = radius_to_display(map_prefetch_user_radius_m_value);
    let map_prefetch_rocket_radius_value = radius_to_display(map_prefetch_rocket_radius_m_value);
    let cache_budget_percent = if cache_budget_bytes > 0 {
        (measured_cache_bytes as f64 / cache_budget_bytes as f64) * 100.0
    } else {
        0.0
    };
    let cache_budget_percent_label = format!("{cache_budget_percent:.1}%");
    let log_artifacts = debug_log::list_log_artifacts();
    let cache_budget_warning = if measured_cache_bytes >= cache_budget_bytes {
        Some(localized_copy(
            &language,
            "Used cache storage is over the configured limit.",
            "El almacenamiento de cache usado supera el limite configurado.",
            "Le stockage cache utilise depasse la limite configuree.",
        ))
    } else if cache_budget_percent >= 85.0 {
        Some(localized_copy(
            &language,
            "Used cache storage is close to the configured limit.",
            "El almacenamiento de cache usado esta cerca del limite configurado.",
            "Le stockage cache utilise approche la limite configuree.",
        ))
    } else {
        None
    };

    let card_style = format!(
        "padding:16px; border-radius:14px; border:1px solid {}; background:{}; display:flex; flex-direction:column; gap:12px;",
        theme.border, theme.panel_background
    );
    let chip_selected = super::form_controls::choice_chip_style(&theme, true);
    let chip_idle = super::form_controls::choice_chip_style(&theme, false);
    let chip_disabled = format!(
        "padding:8px 12px; border-radius:999px; border:1px solid {}; background:{}; color:{}; font-family:var(--gs-font); font-size:0.9rem; font-weight:600; cursor:not-allowed; opacity:0.5; filter:saturate(0.7);",
        theme.button_border, theme.button_background, theme.button_text
    );

    let section_general = localized_copy(
        &language,
        "Language and time",
        "Idioma y hora",
        "Langue et heure",
    );
    let section_appearance = localized_copy(&language, "Appearance", "Apariencia", "Apparence");
    let section_map = localized_copy(&language, "Map", "Mapa", "Carte");
    let section_network = localized_copy(&language, "Network", "Red", "Reseau");
    let section_charts = localized_copy(&language, "Charts", "Graficas", "Graphiques");
    let section_calibration =
        localized_copy(&language, "Calibration", "Calibracion", "Calibration");
    let section_storage = localized_copy(&language, "Storage", "Almacenamiento", "Stockage");
    let section_logs = localized_copy(&language, "Logs", "Registros", "Journaux");
    let settings_tab_general = localized_copy(&language, "General", "General", "General");
    let settings_tab_map = localized_copy(&language, "Map", "Mapa", "Carte");
    let settings_tab_telemetry = localized_copy(&language, "Telemetry", "Telemetria", "Telemetrie");
    let settings_tab_data = localized_copy(&language, "Data", "Datos", "Donnees");
    let settings_tab_history = localized_copy(&language, "History", "Historial", "Historique");
    let settings_tab_maintenance =
        localized_copy(&language, "Maintenance", "Mantenimiento", "Maintenance");
    let section_data_filters = localized_copy(
        &language,
        "Data Display Filters",
        "Filtros de visualizacion de datos",
        "Filtres d'affichage des donnees",
    );
    let data_filters_desc = localized_copy(
        &language,
        "Overrides only change how live data is displayed. Raw telemetry remains saved and cached unchanged.",
        "Los ajustes solo cambian como se muestran los datos en vivo. La telemetria sin procesar se guarda y conserva sin cambios.",
        "Ces reglages ne changent que l'affichage des donnees en direct. La telemetrie brute reste enregistree et mise en cache sans modification.",
    );
    let data_filter_none_configured = localized_copy(
        &language,
        "No groundstation data tabs are available yet.",
        "Aun no hay pestanas de datos de la estacion disponibles.",
        "Aucun onglet de donnees station sol n'est encore disponible.",
    );
    let section_cache_control = localized_copy(
        &language,
        "Cache Control",
        "Control de cache",
        "Controle cache",
    );
    let storage_breakdown_title = localized_copy(
        &language,
        "Used Storage",
        "Almacenamiento usado",
        "Stockage utilise",
    );
    let prefetch_title = localized_copy(
        &language,
        "Map Tile Prefetch",
        "Precarga del mapa",
        "Prechargement carte",
    );
    let prefetch_desc = localized_copy(
        &language,
        "Caches the station's map tiles on this device in the background: first the view the map opens at, then everything within the User and Rocket Prefetch Radius at every zoom. The map shows cached tiles first, so it opens instantly and keeps working when the station is out of reach.\n\nIt runs again only for a new station, a moved pad or operator, or a changed radius, and continues where it stopped if interrupted; tiles older than a week are refreshed then. It waits while the app is hidden or the station is disconnected, and holds off on data saver, a slow network or a low battery.",
        "Guarda en segundo plano los mosaicos del mapa de la estacion en este dispositivo: primero la vista con la que abre el mapa, luego todo dentro del radio de precarga del usuario y del cohete en cada zoom. El mapa usa primero los mosaicos guardados: abre al instante y sigue funcionando sin la estacion.\n\nSolo vuelve a ejecutarse con otra estacion, otra posicion de la plataforma o del usuario, o otro radio, y continua donde se detuvo si se interrumpe; entonces renueva los mosaicos de mas de una semana. Espera mientras la app esta oculta o la estacion desconectada, y se detiene con ahorro de datos, red lenta o bateria baja.",
        "Met en cache en arriere-plan les tuiles de la station sur cet appareil : d'abord la vue d'ouverture de la carte, puis tout le rayon de prechargement utilisateur et fusee a chaque zoom. La carte utilise d'abord les tuiles en cache : elle s'ouvre aussitot et fonctionne sans la station.\n\nIl ne recommence que pour une autre station, une autre position du pas de tir ou de l'utilisateur, ou un autre rayon, et reprend ou il s'est arrete s'il est interrompu ; il renouvelle alors les tuiles de plus d'une semaine. Il attend tant que l'app est masquee ou la station deconnectee, et s'abstient en economie de donnees, sur un reseau lent ou avec une batterie faible.",
    );
    let prefetch_on = localized_copy(&language, "Enabled", "Activado", "Active");
    let prefetch_off = localized_copy(&language, "Disabled", "Desactivado", "Desactive");
    let data_cache_title = localized_copy(
        &language,
        "Data Cache",
        "Cache de datos",
        "Cache de donnees",
    );
    let data_cache_desc = localized_copy(
        &language,
        "Stores recent telemetry locally for faster startup and offline recovery.",
        "Guarda telemetria reciente localmente para inicio mas rapido y recuperacion sin conexion.",
        "Stocke la telemetrie recente localement pour un demarrage plus rapide et la recuperation hors ligne.",
    );
    let tile_cache_title = localized_copy(
        &language,
        "Map Tile Cache",
        "Cache de mosaicos",
        "Cache des tuiles",
    );
    let tile_cache_desc = localized_copy(
        &language,
        "Stores fetched map tiles locally for faster reloads and offline map recovery.",
        "Guarda mosaicos del mapa localmente para recargas mas rapidas y recuperacion sin conexion.",
        "Stocke les tuiles localement pour des rechargements plus rapides et la recuperation hors ligne.",
    );
    let cache_budget_title = localized_copy(
        &language,
        "Cache Storage Limit",
        "Limite de almacenamiento de cache",
        "Limite de stockage cache",
    );
    let cache_budget_desc = localized_copy(
        &language,
        "Maximum local storage to use for app data and map tile caches.",
        "Almacenamiento local maximo para datos de la app y cache de mosaicos.",
        "Stockage local maximal pour les donnees de l'application et les tuiles.",
    );
    let cache_budget_used_label = localized_copy(&language, "Used", "Usado", "Utilise");
    let prefetch_estimate_title = localized_copy(
        &language,
        "Next Map Prefetch Estimate",
        "Estimacion de la proxima precarga",
        "Estimation du prochain prechargement",
    );
    let prefetch_estimate_waiting = localized_copy(
        &language,
        "Waiting for map context.",
        "Esperando contexto del mapa.",
        "En attente du contexte carte.",
    );
    let prefetch_estimate_user_label = localized_copy(
        &language,
        "User radius",
        "Radio del usuario",
        "Rayon utilisateur",
    );
    let prefetch_estimate_rocket_label = localized_copy(
        &language,
        "Rocket radius",
        "Radio del cohete",
        "Rayon fusee",
    );
    let prefetch_estimate_combined_label =
        localized_copy(&language, "Combined", "Combinado", "Combine");
    let prefetch_user_radius_title = localized_copy(
        &language,
        "User Prefetch Radius",
        "Radio de precarga del usuario",
        "Rayon de prechargement utilisateur",
    );
    let prefetch_rocket_radius_title = localized_copy(
        &language,
        "Rocket Prefetch Radius",
        "Radio de precarga del cohete",
        "Rayon de prechargement fusee",
    );
    let prefetch_radius_desc = localized_copy(
        &language,
        "Distance of map tiles to grab around each location.",
        "Distancia de mosaicos a capturar alrededor de cada ubicacion.",
        "Distance de tuiles a recuperer autour de chaque position.",
    );
    let calibration_samples_title = localized_copy(
        &language,
        "Capture Sample Count",
        "Cantidad de muestras",
        "Nombre d'echantillons",
    );
    let calibration_samples_desc = localized_copy(
        &language,
        "Used when capturing and averaging live raw samples for calibration points and sequences.",
        "Se usa al capturar y promediar muestras crudas en vivo para puntos y secuencias de calibracion.",
        "Utilise lors de la capture et de la moyenne des echantillons bruts en direct pour les points et sequences d'etalonnage.",
    );
    let language_title = localized_copy(&language, "Language", "Idioma", "Langue");
    let language_desc = localized_copy(
        &language,
        "Localizes dashboard tab labels, settings copy, and core chrome.",
        "Localiza las pestanas, los textos de ajustes y partes clave de la interfaz.",
        "Localise les onglets, les textes de configuration et les elements principaux.",
    );
    let theme_title = localized_copy(&language, "Theme", "Tema", "Thème");
    let theme_desc = localized_copy(
        &language,
        "The colours of this app on this device: the Ground Station's own theme or one of the built-in themes. Each card previews its background, cards, text, accent and status colour.",
        "Los colores de esta app en este dispositivo: el tema de la Estación terrestre o uno de los temas integrados. Cada tarjeta muestra su fondo, tarjetas, texto, acento y color de estado.",
        "Les couleurs de cette app sur cet appareil : le thème de la Station au sol ou l’un des thèmes intégrés. Chaque carte montre son fond, ses cartes, son texte, son accent et sa couleur d’état.",
    );
    let units_title = localized_copy(
        &language,
        "Distance Units",
        "Unidades de distancia",
        "Unites de distance",
    );
    let time_format_title = localized_copy(
        &language,
        "Time format",
        "Formato de hora",
        "Format d'heure",
    );
    let time_format_desc = localized_copy(
        &language,
        "Shows network epoch time in your device's local timezone using either 12-hour or 24-hour clock formatting.",
        "Muestra la hora de red en la zona horaria local del dispositivo usando formato de 12 o 24 horas.",
        "Affiche l'heure reseau dans le fuseau local de l'appareil avec un format 12 heures ou 24 heures.",
    );
    let time_format_12h = localized_copy(&language, "12-hour", "12 horas", "12 heures");
    let time_format_24h = localized_copy(&language, "24-hour", "24 horas", "24 heures");
    let units_desc = localized_copy(
        &language,
        "Controls the rocket distance label and the live guide line readout on the map.",
        "Controla la distancia al cohete y la lectura de la linea guia en el mapa.",
        "Controle la distance vers la fusee et la lecture de la ligne guide sur la carte.",
    );
    let metric_label = localized_copy(&language, "Metric", "Metrico", "Metrique");
    let imperial_label = localized_copy(&language, "Imperial", "Imperial", "Imperial");
    let metric_hint = localized_copy(
        &language,
        "Meters below 1 km, then kilometers.",
        "Metros hasta 1 km y luego kilometros.",
        "Metres jusqu'a 1 km puis kilometres.",
    );
    let imperial_hint = localized_copy(
        &language,
        "Feet below 1000 ft, then miles.",
        "Pies hasta 1000 ft y luego millas.",
        "Pieds jusqu'a 1000 ft puis miles.",
    );
    let map_header_distance_title = localized_copy(
        &language,
        "Map Distance",
        "Distancia del mapa",
        "Distance de la carte",
    );
    let map_header_distance_desc = localized_copy(
        &language,
        "Shows or hides the live distance in the map header.",
        "Muestra u oculta la distancia en vivo en el encabezado del mapa.",
        "Affiche ou masque la distance en direct dans l'en-tete de la carte.",
    );
    let map_header_altitude_title = localized_copy(
        &language,
        "Map Altitude",
        "Elevacion del mapa",
        "Altitude de la carte",
    );
    let map_header_altitude_desc = localized_copy(
        &language,
        "Shows or hides rocket and user elevation in the map header.",
        "Muestra u oculta la elevacion del cohete y del usuario en el encabezado del mapa.",
        "Affiche ou masque l'altitude de la fusee et de l'utilisateur dans l'en-tete de la carte.",
    );
    let map_header_on = localized_copy(&language, "Show", "Mostrar", "Afficher");
    let map_header_off = localized_copy(&language, "Hide", "Ocultar", "Masquer");
    let user_location_title = localized_copy(
        &language,
        "User Location Source",
        "Origen de ubicacion",
        "Source de position",
    );
    let user_location_desc = localized_copy(
        &language,
        "Use live sensor location when available, or disable tracking and enter coordinates manually.",
        "Usa la ubicacion del sensor cuando este disponible, o desactiva el seguimiento e ingresa coordenadas manualmente.",
        "Utilise la position du capteur si disponible, ou desactivez le suivi et saisissez les coordonnees manuellement.",
    );
    let user_location_sensor_label = localized_copy(&language, "Sensor", "Sensor", "Capteur");
    let user_location_manual_label = localized_copy(&language, "Manual", "Manual", "Manuel");
    let manual_lat_title = localized_copy(
        &language,
        "Manual Latitude",
        "Latitud manual",
        "Latitude manuelle",
    );
    let manual_lon_title = localized_copy(
        &language,
        "Manual Longitude",
        "Longitud manual",
        "Longitude manuelle",
    );
    let manual_location_desc = localized_copy(
        &language,
        "Used when manual location mode is selected. Latitude must be between -90 and 90, longitude between -180 and 180.",
        "Se usa cuando el modo manual esta seleccionado. La latitud debe estar entre -90 y 90 y la longitud entre -180 y 180.",
        "Utilise lorsque le mode manuel est selectionne. La latitude doit etre comprise entre -90 et 90 et la longitude entre -180 et 180.",
    );
    let manual_location_invalid = localized_copy(
        &language,
        "Enter a valid latitude and longitude to use manual location.",
        "Ingresa una latitud y longitud validas para usar ubicacion manual.",
        "Saisissez une latitude et une longitude valides pour utiliser la position manuelle.",
    );
    let user_heading_title = localized_copy(
        &language,
        "User Heading Source",
        "Origen de orientacion",
        "Source de cap",
    );
    let user_heading_desc = localized_copy(
        &language,
        "Use live orientation sensors when available, or disable heading tracking and enter a manual heading.",
        "Usa sensores de orientacion cuando esten disponibles, o desactiva el seguimiento e ingresa un rumbo manual.",
        "Utilise les capteurs d'orientation si disponibles, ou desactivez le suivi et saisissez un cap manuel.",
    );
    let user_heading_sensor_label = localized_copy(&language, "Sensor", "Sensor", "Capteur");
    let user_heading_manual_label = localized_copy(&language, "Manual", "Manual", "Manuel");
    let manual_heading_title =
        localized_copy(&language, "Manual Heading", "Rumbo manual", "Cap manuel");
    let manual_heading_desc = localized_copy(
        &language,
        "Used when manual heading mode is selected. Enter degrees from 0 to 360.",
        "Se usa cuando el modo manual de rumbo esta seleccionado. Ingresa grados de 0 a 360.",
        "Utilise lorsque le mode manuel du cap est selectionne. Saisissez des degres de 0 a 360.",
    );
    let manual_heading_invalid = localized_copy(
        &language,
        "Enter a valid heading to use manual orientation.",
        "Ingresa un rumbo valido para usar orientacion manual.",
        "Saisissez un cap valide pour utiliser l'orientation manuelle.",
    );
    let network_anim_title = localized_copy(
        &language,
        "Flow Animations",
        "Animaciones de flujo",
        "Animations de flux",
    );
    let network_anim_desc = localized_copy(
        &language,
        "Controls animated directional lanes on the network graph.",
        "Controla los carriles animados direccionales en el grafo de red.",
        "Controle les voies directionnelles animees sur le graphe reseau.",
    );
    let flow_on_label = localized_copy(&language, "On", "Activado", "Active");
    let flow_off_label = localized_copy(&language, "Off", "Desactivado", "Desactive");
    let topology_layout_title = localized_copy(
        &language,
        "Topology Layout",
        "Diseno de topologia",
        "Disposition topologie",
    );
    let topology_layout_desc = localized_copy(
        &language,
        "Choose whether the network graph expands across columns or down rows.",
        "Elige si el grafo de red se expande en columnas o en filas.",
        "Choisissez si le graphe reseau s'etend en colonnes ou en lignes.",
    );
    let remote_alert_ack_title = localized_copy(
        &language,
        "Remote Alert Acknowledgements",
        "Confirmaciones remotas de alertas",
        "Accuses d'alerte distants",
    );
    let remote_alert_ack_desc = localized_copy(
        &language,
        "Applies warning and error acknowledgements broadcast by the backend or hardware panel to this client.",
        "Aplica en este cliente las confirmaciones de avisos y errores difundidas por el backend o el panel fisico.",
        "Applique sur ce client les acquittements d'alertes et d'erreurs diffuses par le backend ou le panneau materiel.",
    );
    let topology_columns_label = localized_copy(&language, "Columns", "Columnas", "Colonnes");
    let topology_rows_label = localized_copy(&language, "Rows", "Filas", "Lignes");
    let chart_labels_title = localized_copy(
        &language,
        "State Chart Scale Labels",
        "Etiquetas de escala del grafico de estado",
        "Etiquettes d'echelle du graphe d'etat",
    );
    let chart_labels_desc = localized_copy(
        &language,
        "Reserve a side rail for normalized labels or stack them vertically with guide lines into the Y axis.",
        "Reserva un riel lateral para las etiquetas normalizadas o apilalas verticalmente con guias hacia el eje Y.",
        "Reserve un rail lateral pour les etiquettes normalisees ou empilez-les verticalement avec des guides vers l'axe Y.",
    );
    let chart_labels_side = localized_copy(&language, "Side Rail", "Riel lateral", "Rail lateral");
    let chart_labels_vertical = localized_copy(&language, "Vertical", "Vertical", "Vertical");
    let chart_gap_title = localized_copy(
        &language,
        "Interpolation Gap Threshold",
        "Umbral de interpolacion",
        "Seuil d'interpolation",
    );
    let chart_gap_desc = localized_copy(
        &language,
        "Milliseconds a sample gap can last before the chart switches to dashed interpolated segments.",
        "Milisegundos que puede durar un hueco antes de mostrar segmentos interpolados discontinuos.",
        "Millisecondes qu'un trou peut durer avant d'afficher des segments interpoles en pointille.",
    );
    let clear_data_cache_title =
        localized_copy(&language, "Clear Cache", "Limpiar cache", "Vider le cache");
    let clear_data_map_cache_title = localized_copy(
        &language,
        "Clear Cache and Map Tiles",
        "Limpiar cache y mosaicos",
        "Vider cache et tuiles",
    );
    let clear_all_caches_title = localized_copy(
        &language,
        "Clear All Caches",
        "Limpiar todos los caches",
        "Vider tous les caches",
    );
    let clear_cache_done_title =
        localized_copy(&language, "Cache Cleared", "Cache limpiada", "Cache vide");
    let clear_current_data_title = localized_copy(
        &language,
        "Clear Current Data",
        "Borrar datos actuales",
        "Effacer les donnees actuelles",
    );
    let clear_data_cache_desc = localized_copy(
        &language,
        "Clears telemetry, chart, and runtime data caches without removing map tiles or layout cache.",
        "Limpia telemetria, graficas y caches de datos sin borrar mosaicos ni layout.",
        "Efface les caches de telemetrie, graphes et donnees sans supprimer les tuiles ni la disposition.",
    );
    let clear_current_data_desc = localized_copy(
        &language,
        "Clears the current live telemetry and removes the saved data cache without reconnecting or reseeding.",
        "Borra la telemetria en vivo actual y elimina la cache de datos guardada sin reconectar ni recargar.",
        "Efface la telemetrie en direct actuelle et supprime le cache de donnees enregistre sans reconnexion ni reseed.",
    );
    let clear_data_map_cache_desc = localized_copy(
        &language,
        "Clears data caches and cached map tiles without removing layout cache.",
        "Limpia caches de datos y mosaicos del mapa sin borrar el layout.",
        "Efface les caches de donnees et les tuiles de carte sans supprimer la disposition.",
    );
    let clear_all_caches_desc = localized_copy(
        &language,
        "Clears data caches, cached map tiles, and cached layout files.",
        "Limpia datos, mosaicos del mapa y layouts en cache.",
        "Efface les donnees, les tuiles de carte et les dispositions en cache.",
    );

    let prefetch_now_title = localized_copy(
        &language,
        "Prefetch Map Tiles",
        "Precargar mosaicos",
        "Precharger les tuiles",
    );
    let prefetch_started_label = localized_copy(
        &language,
        "Map tile prefetch queued.",
        "Precarga de mosaicos en cola.",
        "Prechargement des tuiles lance.",
    );
    let reset_app_data_title = localized_copy(
        &language,
        "Reset App Data",
        "Restablecer datos",
        "Reinitialiser les donnees",
    );
    let reset_app_data_desc = localized_copy(
        &language,
        "Purges local tokens, saved settings, cached map tiles, and cached frontend data.",
        "Elimina tokens locales, ajustes guardados, mosaicos de mapa en cache y caches de datos del frontend.",
        "Supprime les jetons locaux, les reglages enregistres, les tuiles en cache et les caches de donnees du frontend.",
    );
    let danger_idle = format!(
        "padding:8px 12px; border-radius:999px; border:1px solid {}; background:{}; color:{}; font-family:var(--gs-font); font-size:0.9rem; font-weight:700; cursor:pointer;",
        theme.warning_border, theme.warning_background, theme.warning_text
    );
    let confirm_idle = format!(
        "padding:8px 12px; border-radius:999px; border:1px solid {}; background:{}; color:{}; font-family:var(--gs-font); font-size:0.9rem; font-weight:700; cursor:pointer;",
        theme.button_border, theme.button_background, theme.button_text
    );
    let reset_confirm_title = localized_copy(
        &language,
        "Confirm Reset",
        "Confirmar restablecimiento",
        "Confirmer la reinitialisation",
    );
    let reset_confirm_desc = localized_copy(
        &language,
        "This will clear login data, saved settings, cached map tiles, and cached frontend data.",
        "Esto borrara el inicio de sesion, los ajustes guardados, los mosaicos en cache y los caches de datos del frontend.",
        "Cela effacera la session, les reglages enregistres, les tuiles en cache et les caches de donnees du frontend.",
    );
    let cancel_label = localized_copy(&language, "Cancel", "Cancelar", "Annuler");
    let cache_cleared_label = localized_copy(
        &language,
        "Caches cleared and reload started.",
        "Cache limpiada y recarga iniciada.",
        "Caches vides et rechargement lance.",
    );
    let reset_done_label = localized_copy(
        &language,
        "App data cleared.",
        "Datos borrados.",
        "Donnees effacees.",
    );
    let logs_cleared_label = localized_copy(
        &language,
        "Logs cleared.",
        "Registros borrados.",
        "Journaux effaces.",
    );
    let logs_opened_label = localized_copy(
        &language,
        if cfg!(target_arch = "wasm32") {
            "Log download started."
        } else if cfg!(any(target_os = "android", target_os = "ios")) {
            "Share sheet opened."
        } else {
            "Log folder opened."
        },
        if cfg!(target_arch = "wasm32") {
            "Descarga de registros iniciada."
        } else if cfg!(any(target_os = "android", target_os = "ios")) {
            "Menu para compartir abierto."
        } else {
            "Carpeta de registros abierta."
        },
        if cfg!(target_arch = "wasm32") {
            "Telechargement des journaux lance."
        } else if cfg!(any(target_os = "android", target_os = "ios")) {
            "Menu de partage ouvert."
        } else {
            "Dossier des journaux ouvert."
        },
    );
    let logs_export_title = localized_copy(
        &language,
        if cfg!(target_arch = "wasm32") {
            "Download Logs"
        } else if cfg!(any(target_os = "android", target_os = "ios")) {
            "Share Logs"
        } else {
            "View Logs"
        },
        if cfg!(target_arch = "wasm32") {
            "Descargar registros"
        } else if cfg!(any(target_os = "android", target_os = "ios")) {
            "Compartir registros"
        } else {
            "Ver registros"
        },
        if cfg!(target_arch = "wasm32") {
            "Telecharger les journaux"
        } else if cfg!(any(target_os = "android", target_os = "ios")) {
            "Partager les journaux"
        } else {
            "Voir les journaux"
        },
    );
    let logs_clear_title = localized_copy(
        &language,
        "Clear Logs",
        "Borrar registros",
        "Effacer les journaux",
    );
    let logs_clear_desc = localized_copy(
        &language,
        "Deletes the locally stored frontend debug logs without touching saved settings or caches.",
        "Elimina los registros locales de depuracion del frontend sin tocar ajustes guardados ni cache.",
        "Supprime les journaux de debogage locaux du frontend sans toucher aux reglages ni aux caches.",
    );
    let prefetch_disabled_label = localized_copy(
        &language,
        "Enable Map Tile Cache and Map Tile Prefetch to run a manual prefetch.",
        "Activa Cache de mosaicos y Precarga del mapa para ejecutar una precarga manual.",
        "Activez le cache des tuiles et le prechargement carte pour lancer un prechargement manuel.",
    );
    let confirm_action_label =
        localized_copy(&language, "Clear Everything", "Borrar todo", "Tout effacer");
    let english_label = "English".to_string();
    let spanish_label = "Español".to_string();
    let french_label = "Français".to_string();
    let backend_theme_label = localized_copy(
        &language,
        "Ground Station theme",
        "Tema de la Estacion terrestre",
        "Theme de la Station au sol",
    );
    let theme_choices = super::theme_picker::choices(
        &language,
        &station_theme.clone().unwrap_or_default(),
        backend_theme_label.clone(),
    );
    let can_manual_prefetch = map_tile_cache_enabled_value && map_prefetch_enabled_value;
    let manual_location_valid =
        super::parse_manual_user_coords_strings(&manual_user_lat_value, &manual_user_lon_value)
            .is_some();
    let manual_heading_valid =
        super::parse_manual_heading_string(&manual_user_heading_value).is_some();

    use_effect(move || {
        js_eval(
            r#"
            (function() {
              if (window.__gs26_cache_budget_settings_timer) return;
              const humanBytes = (bytes) => {
                const units = ["B", "KiB", "MiB", "GiB"];
                let value = Math.max(0, Number(bytes) || 0);
                let unit = 0;
                while (value >= 1024 && unit + 1 < units.length) {
                  value /= 1024;
                  unit += 1;
                }
                return `${unit === 0 ? value.toFixed(0) : value.toFixed(2)} ${units[unit]}`;
              };
              const update = () => {
                const root = document.getElementById("gs26-cache-budget-summary");
                if (!root) {
                  clearInterval(window.__gs26_cache_budget_settings_timer);
                  window.__gs26_cache_budget_settings_timer = null;
                  return;
                }
                const budgetBytes = Number(root.dataset.budgetBytes || 0);
                const measuredBytes = Number(root.dataset.measuredBytes || 0);
                const estimate = window.__gs26_ground_map_prefetch_estimate || {};
                const context = window.__gs26_ground_map_prefetch_context || {};
                const prefetchEnabled = typeof window.__gs26_prefetch_enabled === "boolean"
                  ? window.__gs26_prefetch_enabled
                  : true;
                const summaryStatus = String(estimate.summaryStatus || context.summaryStatus || "");
                const summaryMessage = String(estimate.summaryMessage || context.summaryMessage || "");
                const combinedTiles = Number(estimate.combinedTiles || estimate.tiles || 0);
                const combinedBytes = Number(estimate.combinedEstimatedBytes || estimate.estimatedBytes || 0);
                const tileBytes = Number(estimate.estimatedTileBytes || 0);
                const projected = measuredBytes + combinedBytes;
                const setEstimateText = (id, tiles, bytes, waitingText) => {
                  const el = document.getElementById(id);
                  if (!el) return;
                  const next = Number(tiles) > 0
                    ? `${Number(tiles)} tiles x ${humanBytes(tileBytes)} = ${humanBytes(bytes)}`
                    : waitingText || el.dataset.waitingText || "Waiting for map context.";
                  if (el.textContent !== next) el.textContent = next;
                };
                setEstimateText("gs26-prefetch-user-estimate-text", Number(estimate.userTiles || 0), Number(estimate.userEstimatedBytes || 0), String(estimate.userMessage || context.userMessage || ""));
                setEstimateText("gs26-prefetch-rocket-estimate-text", Number(estimate.rocketTiles || 0), Number(estimate.rocketEstimatedBytes || 0), String(estimate.rocketMessage || context.rocketMessage || ""));
                setEstimateText("gs26-prefetch-combined-estimate-text", combinedTiles, combinedBytes, String(estimate.summaryMessage || context.summaryMessage || ""));
                const warningText = document.getElementById("gs26-prefetch-estimate-warning");
                if (warningText) {
                  let nextWarning = "";
                  const hasRunnablePlan = prefetchEnabled && combinedTiles > 0 && combinedBytes > 0;
                  if (hasRunnablePlan && budgetBytes > 0 && combinedBytes > budgetBytes) {
                    nextWarning = "This prefetch is larger than the configured cache limit.";
                  } else if (hasRunnablePlan && budgetBytes > 0 && projected > budgetBytes) {
                    nextWarning = `This prefetch may exceed the cache limit (${humanBytes(projected)} projected).`;
                  } else if (hasRunnablePlan && (summaryStatus === "tracking" || (estimate.userAvailable && !estimate.rocketAvailable))) {
                    nextWarning = summaryMessage;
                  }
                  if (warningText.textContent !== nextWarning) warningText.textContent = nextWarning;
                  const nextDisplay = nextWarning ? "block" : "none";
                  if (warningText.style.display !== nextDisplay) warningText.style.display = nextDisplay;
                }
              };
              window.__gs26_cache_budget_settings_timer = window.setInterval(update, 2000);
              update();
            })();
            "#,
        );
    });

    let station_connected = station_settings.is_some();
    // The header's path names the open section as the section list does.
    let client_section_labels: Vec<(&'static str, String)> = vec![
        ("account", "Account".to_string()),
        ("layout", "Layout".to_string()),
        ("tools", "Tools".to_string()),
        ("general", settings_tab_general.clone()),
        ("map", settings_tab_map.clone()),
        ("telemetry", settings_tab_telemetry.clone()),
        ("data", settings_tab_data.clone()),
        ("history", settings_tab_history.clone()),
        ("maintenance", settings_tab_maintenance.clone()),
        ("keyboard", "Keyboard".to_string()),
        ("watch", "Watch".to_string()),
        ("station", "Station".to_string()),
        ("about", "About".to_string()),
    ];
    let close_label = localized_copy(&language, "Close", "Cerrar", "Fermer");
    let wide = super::settings_header::use_wide();
    let mut expanded = use_signal(std::collections::BTreeSet::<&'static str>::new);
    // Where Settings is. On a station's dashboard the first page is the
    // choice between Client and Ground Station; otherwise it is the Client
    // list. The connection is taken when Settings opens: one that comes or
    // goes while it is open applies the next time it opens.
    let nav_connected = use_hook(|| station_connected);
    use_hook(move || {
        *super::settings_navigation::NAV_CONNECTED.write() = nav_connected;
        // Away from a station only Client is shown: a Ground Station place
        // kept for reopening is dropped so Back acts on what is shown.
        if !nav_connected {
            super::settings_navigation::settle_without_station();
        }
    });
    use_effect(move || {
        let now = wide();
        if *super::settings_navigation::WIDE.peek() != now {
            *super::settings_navigation::WIDE.write() = now;
        }
    });
    let choosing = nav_connected && !*super::settings_navigation::CHOSEN.read();
    let station_side = nav_connected && !choosing && settings_scope.read().as_str() == "station";
    let side_label = if station_side {
        "Ground Station"
    } else {
        "Client"
    };
    let page_label = if station_side {
        super::settings_navigation::SECTION_OPEN.read().then(|| {
            super::settings_navigation::SECTION
                .read()
                .label()
                .to_string()
        })
    } else {
        let current = active_settings_tab.read().clone();
        client_section_labels
            .iter()
            .find(|(key, _)| *key == current)
            .map(|(_, label)| label.clone())
    };
    // Wide window: the side's list stays on the left with the open page on
    // the right; nothing opens by itself, the page area waits for a pick.
    // Phone: the list is a page and each row opens its page.
    let wide_now = wide() && !choosing && on_close.is_some();
    let side_by_side = wide_now && !station_side;
    use super::settings_header::Crumb;
    use super::settings_navigation::Leave;
    let settings_crumb = || Crumb {
        label: title.clone(),
        to: Leave::Root,
    };
    let (header_title, header_crumbs, header_current, header_back, back_label) = if choosing {
        (title.clone(), Vec::new(), None, false, String::new())
    } else if let Some(page) = page_label.clone() {
        let mut crumbs: Vec<Crumb> = nav_connected.then(settings_crumb).into_iter().collect();
        crumbs.push(Crumb {
            label: side_label.to_string(),
            to: Leave::Side,
        });
        let back = if station_side {
            "Back to all Ground Station settings"
        } else {
            "Back to all settings"
        };
        (
            title.clone(),
            crumbs,
            Some(page),
            // Wide: Back stays for Escape and the system Back, hidden; away
            // from a station there is nothing above the Client list.
            !wide_now || nav_connected,
            back.to_string(),
        )
    } else if nav_connected {
        (
            title.clone(),
            vec![settings_crumb()],
            Some(side_label.to_string()),
            true,
            format!("Back to {title}"),
        )
    } else {
        (
            format!("{side_label} settings"),
            Vec::new(),
            None,
            false,
            String::new(),
        )
    };
    rsx! {
        style { {include_str!("../controls.css")} }
        style { {SETTINGS_LIST_CSS} }
        style { {super::form_controls::SETTINGS_FORM_CSS} }
        div { class:"gs26-settings", "aria-label": "{title}", "data-wide": if side_by_side { "true" } else { "false" }, style: "--gs-control-bg:{theme.button_background};--gs-control-border:{theme.button_border};--gs-control-text:{theme.button_text};--gs-field-bg:{theme.panel_background_alt};--gs-field-text:{theme.text_primary};padding:16px; overflow:visible; font-family:var(--gs-font); color:{theme.text_primary};",
            if let Some(on_close) = on_close {
                super::settings_header::SettingsHeader {
                    title: header_title.clone(),
                    crumbs: header_crumbs.clone(),
                    current: header_current.clone(),
                    show_back: header_back,
                    back_hidden: wide_now,
                    back_label: back_label.clone(),
                    close_label: close_label.clone(),
                    on_close: move |_| { confirm_reset.set(false); on_close.call(()) },
                }
            }
            // Station settings exist only while connected to a station's
            // dashboard; disconnected, Settings opens on the Client list.
            if choosing {
                div { class: "gs26-settings-sidebar gs26-settings-choice",
                    if station_connected && super::account_settings::AccountView::of(crate::auth::current_session().as_ref()).user.is_none() && can_sign_in {
                        div { style: "margin:0 0 12px;",
                            button { r#type: "button", class: "gs-btn gs-btn--primary", "data-settings-sign-in": "",
                                onclick: move |_| { super::settings_navigation::select_scope("client"); sign_in_from_root.set(true); active_settings_tab.set("account".to_string()); },
                                "Sign in" }
                        }
                    }
                    nav { class: "gs26-settings-nav", "aria-label": "Settings scope",
                        div { class: "gs26-settings-group",
                            for (scope_key, (scope, label, icon)) in crate::telemetry_dashboard::list_keys::keyed([("client", "Client", "M4 5h16v10H4z M8 19h8 M12 15v4"), ("station", "Ground Station", "M12 13v8 M8 21h8 M5 9a7 7 0 0 1 14 0 M8.5 9a3.5 3.5 0 0 1 7 0 M12 9v.01")], |(s, _, _)| s.to_string()) {
                                div { class: "gs26-settings-row", key: "{scope_key}",
                                    button { r#type: "button", class: "gs26-settings-row-open", "data-settings-scope": scope,
                                        onclick: move |_| { super::settings_navigation::select_scope(scope); if scope == "station" { super::settings_navigation::close_section(); } sign_in_from_root.set(false); confirm_reset.set(false); },
                                        svg { view_box: "0 0 24 24", "aria-hidden": "true", path { d: icon } }
                                        span { "{label}" }
                                    }
                                    span { class: "gs26-settings-chevron", "aria-hidden": "true", "›" }
                                }
                            }
                        }
                    }
                    // The station's operating mode, once the station has reported one.
                    if station_connected && super::station_mode::is_known(&super::station_mode::OPERATING_MODE.read()) {
                        p {role:"status",class:"gs26-operating-mode gs26-settings-footnote", {super::station_mode::description(&super::station_mode::OPERATING_MODE.read(), crate::auth::current_status().station_role.as_deref() == Some("rrls"))} }
                    }
                    p { class: "gs26-settings-footnote", "data-settings-saved-note": "",
                        "Client settings are saved on this device."
                        super::info_modal::InfoButton { title: "Where settings are saved".to_string(), body: "Client settings are saved on this device. Page layout and split view are kept per account and station.\n\nGround Station settings are saved on the station and shared by every client.".to_string() }
                    }
                }
            } else if !station_side {
            {
                let account_view = super::account_settings::AccountView::of(crate::auth::current_session().as_ref());
                let account_summary = account_view.summary();
                let description_context = super::section_descriptions::Context::here(station_connected);
                let mut sections: Vec<(&'static str, String, String, &'static str)> = vec![
                    ("account", "Account".to_string(), super::section_descriptions::account(&account_summary, description_context), "M12 12a4 4 0 1 0 0-8 4 4 0 0 0 0 8 M4 21c0-4 4-6 8-6s8 2 8 6"),
                    ("layout", "Layout".to_string(), super::section_descriptions::client("layout", description_context), "M3 3h7v7H3z M14 3h7v7h-7z M3 14h7v7H3z M14 14h7v7h-7z"),
                    ("tools", "Tools".to_string(), super::section_descriptions::client("tools", description_context), "M4 7h10 M18 7h2 M4 17h4 M12 17h8 M16 5v4 M10 15v4"),
                    ("general", settings_tab_general.clone(), super::section_descriptions::client("general", description_context), "M12 8a4 4 0 1 0 0 8 4 4 0 0 0 0-8 M9 3h6l1 3 3 1 2 5-2 5-3 1-1 3H9l-1-3-3-1-2-5 2-5 3-1z"),
                    ("map", settings_tab_map.clone(), super::section_descriptions::client("map", description_context), "M3 5l6-2 6 2 6-2v16l-6 2-6-2-6 2z M9 3v16 M15 5v16"),
                    ("telemetry", settings_tab_telemetry.clone(), super::section_descriptions::client("telemetry", description_context), "M3 3v18h18 M5 16l4-7 4 5 6-9"),
                    ("data", settings_tab_data.clone(), super::section_descriptions::client("data", description_context), "M4 6h16 M4 12h16 M4 18h10"),
                    ("history", settings_tab_history.clone(), super::section_descriptions::client("history", description_context), "M3 12a9 9 0 1 0 3-6.7 M3 4v5h5 M12 7v5l3 3"),
                    ("maintenance", settings_tab_maintenance.clone(), super::section_descriptions::client("maintenance", description_context), "M14 7l3-3 3 3-3 3 M4 20l9-9 M12 4l8 8"),
                ];
                #[cfg(all(not(target_arch="wasm32"),any(target_os="macos",target_os="linux",target_os="windows")))]
                sections.push(("keyboard", "Keyboard".into(), super::section_descriptions::client("keyboard", description_context), "M3 3h7v7H3z M14 3h7v7h-7z M3 14h7v7H3z M14 14h7v7h-7z"));
                if show_watch_settings {
                    sections.push(("watch", "Watch".to_string(), super::section_descriptions::client("watch", description_context), "M8 2h8l1 4H7z M7 18h10l-1 4H8z M6 6h12v12H6z"));
                }
                if can_choose_station {
                    sections.push(("station", "Station".to_string(), super::section_descriptions::client("station", description_context), super::settings_navigation::StationSection::Network.icon()));
                }
                sections.push(("about", "About".to_string(), super::section_descriptions::client("about", description_context), "M12 3l9 5v8l-9 5-9-5V8z M12 11v6 M12 7v1"));
                let current = active_settings_tab.read().clone();
                let current_label = sections.iter().find(|section| section.0 == current).map(|section| section.1.clone()).unwrap_or_default();
                // The list: the root page on a phone; beside the open page on a wide screen.
                let groups: [(Option<&'static str>, &[&'static str]); 4] = [
                    (None, &["account", "general"]),
                    (Some("Device"), &["layout", "tools", "map", "keyboard", "watch"]),
                    (Some("Data and telemetry"), &["telemetry", "data", "history"]),
                    (Some("App"), &["station", "maintenance", "about"]),
                ];
                if current.is_empty() || wide() {
                    rsx! {
                        div { class: "gs26-settings-sidebar",
                        nav { class: "gs26-settings-nav", "aria-label": "Settings sections",
                            for (group_key, (heading, keys)) in crate::telemetry_dashboard::list_keys::keyed(groups, |(h, _)| h.unwrap_or("main").to_string()) {
                                {
                                    let rows: Vec<_> = keys.iter().filter_map(|key| sections.iter().find(|section| section.0 == *key).cloned()).collect();
                                    rsx! {
                                        if !rows.is_empty() {
                                            div { class: "gs26-settings-group", key: "{group_key}",
                                                if let Some(heading) = heading {
                                                    h3 { class: "gs26-settings-group-title", "{heading}" }
                                                }
                                                for (row_key, (key, label, summary, icon)) in crate::telemetry_dashboard::list_keys::keyed(rows, |r| r.0.to_string()) {
                                                    {
                                                        let items = super::section_descriptions::client_items(key, description_context);
                                                        let open = expanded.read().contains(key);
                                                        let here = current == key;
                                                        rsx! {
                                                            div { class: "gs26-settings-row", key: "{row_key}",
                                                                button { r#type: "button", class: "gs26-settings-row-open", "data-settings-tab": key, title: "{summary}",
                                                                    "aria-current": if here { "page" } else { "false" },
                                                                    onclick: move |_| { sign_in_from_root.set(false); active_settings_tab.set(key.to_string()); },
                                                                    svg { view_box: "0 0 24 24", "aria-hidden": "true", path { d: icon } }
                                                                    span { "{label}" }
                                                                }
                                                                if items.len() > 1 {
                                                                    button { r#type: "button", class: "gs26-settings-row-caret", "aria-expanded": if open { "true" } else { "false" },
                                                                        "aria-label": "Show the parts of {label}",
                                                                        onclick: move |_| { let mut set = expanded.write(); if !set.remove(key) { set.insert(key); } },
                                                                        svg { view_box: "0 0 24 24", "aria-hidden": "true", path { d: "M6 9l6 6 6-6" } }
                                                                    }
                                                                } else {
                                                                    span { class: "gs26-settings-chevron", "aria-hidden": "true", "›" }
                                                                }
                                                            }
                                                            if open && items.len() > 1 {
                                                                ul { class: "gs26-settings-subitems",
                                                                    for (item_key, item) in crate::telemetry_dashboard::list_keys::keyed(items, |i| i.clone()) {
                                                                        li { key: "{item_key}",
                                                                            button { r#type: "button", "data-settings-subitem": "{item}",
                                                                                onclick: {
                                                                                    let item = item.clone();
                                                                                    move |_| {
                                                                                        sign_in_from_root.set(false);
                                                                                        active_settings_tab.set(key.to_string());
                                                                                        super::js_eval(&super::settings_header::scroll_to_part_js(&item));
                                                                                    }
                                                                                },
                                                                                "{item}"
                                                                            }
                                                                        }
                                                                    }
                                                                }
                                                            }
                                                        }
                                                    }
                                                }
                                            }
                                        }
                                    }
                                }
                            }
                        }
                        // Footnote, below the list: where these settings are kept.
                        p { class: "gs26-settings-footnote", "data-settings-saved-note": "",
                            "Saved on this device."
                            super::info_modal::InfoButton { title: "Where settings are saved".to_string(), body: if station_connected { "These settings are saved on this device. Page layout and split view are kept per account and station.\n\nShared station settings are under Ground Station.".to_string() } else { "These settings are saved on this device. Connect to a station for its shared settings.".to_string() } }
                        }
                        }
                    }
                } else if on_close.is_none() {
                    // Without its own header (an embedded Settings), the
                    // section still names itself and offers the way back.
                    rsx! {
                        div { class: "gs-section-header",
                            button { r#type: "button", class: "gs-btn gs-btn--ghost", "aria-label": "Back to all settings", onclick: move |_| active_settings_tab.set(String::new()), "Back" }
                            h2 { "{current_label}" }
                        }
                    }
                } else {
                    rsx! {}
                }
            }
            // The open page: beside the list on a wide screen.
            div { class: "gs26-settings-page",
            if side_by_side && active_settings_tab.read().is_empty() {
                p { class: "gs26-settings-empty", "data-settings-empty": "", "Pick a page" }
            }
            if active_settings_tab.read().as_str() == "keyboard" {
                {desktop_keyboard_settings()}
            }
            if active_settings_tab.read().as_str() == "layout" {
                div { class: "gs26-settings-layout", style: "display:grid; grid-template-columns:repeat(auto-fit, minmax(min(280px, 100%), 1fr)); gap:12px;",
                    if !station_connected {
                        p { style: "margin:0;color:{theme.text_muted};", "Connect to a station to arrange its pages and dashboard." }
                    }
                    if station_connected {
                    div { style: "{card_style}",
                        div { style: "font-size:15px; color:{theme.text_primary}; font-weight:700; display:flex; align-items:center; gap:2px;", span { "Pages" }
                            super::info_modal::InfoButton { title: "Pages".to_string(), body: "Choose which pages appear as tabs in the sidebar and the tab menu, and their order. Every page starts on; pages you take off are hidden until you add them back.\n\nSaved for your account and this station on this device.".to_string() } }
                        button { r#type: "button", style: "{chip_idle}", onclick: move |_| on_open_layout_editor.call(super::layout_editor::PAGES_TARGET.to_string()), "Arrange pages" }
                    }
                    div { style: "{card_style}",
                        div { style: "font-size:15px; color:{theme.text_primary}; font-weight:700; display:flex; align-items:center; gap:2px;", span { "Dashboard" }
                            super::info_modal::InfoButton { title: "Dashboard".to_string(), body: "Choose which cards the Dashboard shows and in what order, add telemetry or camera cards, and set each card's data source with ✎.\n\nCards only display data. They do not affect acquisition or safety controls.".to_string() } }
                        button { r#type: "button", style: "{chip_idle}", onclick: move |_| on_open_layout_editor.call(super::layout_editor::DASHBOARD_TARGET.to_string()), "Arrange dashboard" }
                        div { style: "display:flex;align-items:center;gap:2px;margin-top:8px;font-size:13px;font-weight:600;color:{theme.text_primary};", span { "View" }
                            super::info_modal::InfoButton { title: "Dashboard view".to_string(), body: "Launch aggregate shows each card's capture from the admitted Launch action (30 s or 10 min) instead of the last 60 seconds live. It is available once the station has admitted a Launch action this launch session.\n\nShow picks which state's dashboard is on screen: Automatic follows the station state (when per-state dashboards switch automatically); a state previews that dashboard.\n\nBoth apply to this session only. While either is not the default, the dashboard says so and offers a way back.".to_string() } }
                        super::custom_dashboard::DashboardViewSettings {}
                        crate::telemetry_dashboard::RememberedDetails { section_id: "settings.layout.per_state_dashboards", summary_style: "cursor:pointer;min-height:44px;display:flex;align-items:center;", summary: rsx! { "Per-state dashboards" },
                            super::custom_dashboard::PhaseProfilesEditor {}
                        }
                    }
                    div { style: "{card_style}",
                        div { style: "font-size:15px; color:{theme.text_primary}; font-weight:700; display:flex; align-items:center; gap:2px;", span { "Data" }
                            super::info_modal::InfoButton { title: "Data".to_string(), body: "Choose which charts each Data tab view shows and in what order. Charts you take off come back with + Add.\n\nSaved for your account on this device.".to_string() } }
                        button { r#type: "button", style: "{chip_idle}", onclick: move |_| on_open_layout_editor.call(super::layout_editor::DATA_TARGET.to_string()), "Arrange data" }
                    }
                    }
                    if station_connected && show_watch_settings {
                    div { style: "{card_style}",
                        div { style: "font-size:15px; color:{theme.text_primary}; font-weight:700; display:flex; align-items:center; gap:2px;", span { "Watch" }
                            super::info_modal::InfoButton { title: "Watch".to_string(), body: "The watch's Dashboard (highlighted readings and actions), the cards on its Data tab and their rows, and the order of its other tabs.\n\nSaved with your watch settings: it syncs to your account and to the watch.".to_string() } }
                        button { r#type: "button", style: "{chip_idle}", onclick: move |_| on_open_layout_editor.call(super::watch_companion::layout_target::WATCH_TARGET.to_string()), "Arrange watch" }
                    }
                    }
                    div { style: "{card_style}",
                        div { style: "font-size:15px; color:{theme.text_primary}; font-weight:700;", "Navigation" }
                        label {style:"display:flex;align-items:center;gap:12px;flex-wrap:wrap;",
                            span {"Style"}
                            select {"aria-label":"Navigation",style:"width:auto;min-height:44px;max-width:100%;",value:if *super::navigation_rail::SIDEBAR_NAVIGATION.read() {"sidebar"}else{"tabs"},onchange:move |event| {
                                let sidebar=event.value()=="sidebar";
                                *super::navigation_rail::SIDEBAR_NAVIGATION.write()=sidebar;
                                persist::set_string("navigation-style",if sidebar {"sidebar"}else{"tabs"});
                            }, option {value:"sidebar","Sidebar"} option {value:"tabs","Tab dropdown"}}
                        }
                        super::custom_dashboard::HeaderPinSettings {}
                        if station_connected {
                            button { r#type: "button", style: "{chip_idle}", onclick: move |_| on_reset_layout.call(()), "Reset pages to defaults" }
                        }
                    }
                }
            }
            if active_settings_tab.read().as_str() == "station" && can_choose_station {
                if let Some(chooser) = station_chooser {
                    div { class: "gs-btn-row gs26-station-choice", {chooser} }
                }
            }
            if active_settings_tab.read().as_str() == "about" {
                div { class: "gs26-settings-about", super::super::version_page::VersionTab { theme: theme.clone() } }
            }
            if active_settings_tab.read().as_str() == "account" {
                super::account_settings::AccountSettings { theme: theme.clone(), station_connected, expanded: sign_in_from_root() }
                // Per user and per device: who takes part in the station's
                // proximity lock from here. The lock's rules stay in Ground Station > Safety.
                if station_connected {
                    div { class: "gs-card", "data-account-proximity": "", style: "max-width:640px;margin-top:12px;min-width:0;box-sizing:border-box;",
                        super::proximity_lock_view::ProximityUserSettings {}
                    }
                }
            }
            if show_watch_settings && active_settings_tab.read().as_str() == "watch" {
                super::watch_companion::WatchSettingsSection { theme: theme.clone(), can_arrange: station_connected,
                    on_arrange: move |_| on_open_layout_editor.call(super::watch_companion::layout_target::WATCH_TARGET.to_string()),
                    on_account: move |_| active_settings_tab.set("account".to_string()) }
            }

            if active_settings_tab.read().as_str() == "general" {
            div { style: "display:grid; grid-template-columns:repeat(auto-fit, minmax(min(280px, 100%), 1fr)); gap:12px;",
                if super::live_activity::card_available() {
                    super::live_activity::LiveActivitySettingsCard { theme: theme.clone() }
                }
                div { style: "{card_style}",
                    div { style: "font-size:15px; color:{theme.text_primary}; font-weight:700; display:flex; align-items:center; gap:2px;", span { "Viewing mode" } super::info_modal::InfoButton { title: format!("Viewing mode"), body: format!("The dashboard supports custom telemetry and live camera cards. Optionally show ground controls below your cards. Streamer mode shows delayed video and cycling telemetry; no stream-manager role is needed to watch.") } }
                    div { style: "display:flex; gap:8px; flex-wrap:wrap;",
                        button { aria_pressed: !streamer_mode_enabled, style: if !streamer_mode_enabled { chip_selected.clone() } else { chip_idle.clone() }, onclick: move |_| streamer_mode.set(false), "Dashboard" }
                        button { aria_pressed: streamer_mode_enabled, style: if streamer_mode_enabled { chip_selected.clone() } else { chip_idle.clone() }, onclick: move |_| streamer_mode.set(true), "Streamer" }
                        label { input { r#type:"checkbox", checked:*ground_station_view.read(), onchange:move |event| {let enabled=event.checked();ground_station_view.set(enabled);persist::set_string(&super::ground_station_view_key(),if enabled {"on"}else{"off"});} } " Show ground controls on Dashboard" }
                    }
                }
                div { style: "{card_style}",
                    div { style: "font-size:15px; color:{theme.text_primary}; font-weight:700;", "{section_general}" }
                    div { style: "font-size:13px; color:{theme.text_muted}; display:flex; align-items:center; gap:2px;", span { "{language_title}" } super::info_modal::InfoButton { title: format!("{language_title}"), body: format!("{language_desc}") } }
                    div { style: "display:flex; gap:8px; flex-wrap:wrap;",
                        button {
                            aria_pressed: selected_language == "en",
                            style: if selected_language == "en" { chip_selected.clone() } else { chip_idle.clone() },
                            onclick: move |_| {
                                let code = "en".to_string();
                                language_code.set(code.clone());
                                set_preferred_language(&code);
                            },
                            "{english_label}"
                        }
                        button {
                            aria_pressed: selected_language == "es",
                            style: if selected_language == "es" { chip_selected.clone() } else { chip_idle.clone() },
                            onclick: move |_| {
                                let code = "es".to_string();
                                language_code.set(code.clone());
                                set_preferred_language(&code);
                            },
                            "{spanish_label}"
                        }
                        button {
                            aria_pressed: selected_language == "fr",
                            style: if selected_language == "fr" { chip_selected.clone() } else { chip_idle.clone() },
                            onclick: move |_| {
                                let code = "fr".to_string();
                                language_code.set(code.clone());
                                set_preferred_language(&code);
                            },
                            "{french_label}"
                        }
                    }
                    div { style: "font-size:13px; color:{theme.text_muted}; margin-top:10px; display:flex; align-items:center; gap:2px;", span { "{time_format_title}" } super::info_modal::InfoButton { title: format!("{time_format_title}"), body: format!("{time_format_desc}") } }
                    div { style: "display:flex; gap:8px; flex-wrap:wrap;",
                        button {
                            aria_pressed: !clock_24h_enabled,
                            style: if !clock_24h_enabled { chip_selected.clone() } else { chip_idle.clone() },
                            onclick: move |_| clock_24h.set(false),
                            "{time_format_12h}"
                        }
                        button {
                            aria_pressed: clock_24h_enabled,
                            style: if clock_24h_enabled { chip_selected.clone() } else { chip_idle.clone() },
                            onclick: move |_| clock_24h.set(true),
                            "{time_format_24h}"
                        }
                    }
                    label { style: "display:flex;align-items:center;gap:10px;min-height:44px;cursor:pointer;", "data-settings-reopen": "",
                        input { r#type: "checkbox", style: "width:20px;height:20px;flex:none;margin:0;",
                            checked: *super::settings_navigation::REOPEN_WHERE_LEFT.read(),
                            onchange: move |event| super::settings_navigation::set_reopen_where_left(event.checked()) }
                        span { "Reopen Settings where I left off" }
                        super::info_modal::InfoButton { title: "Reopen Settings where I left off".to_string(), body: "Off: Settings always opens at its first page (Client or Ground Station and the list of pages). On: closing Settings keeps the page you had open for the next time you open it while the app runs.".to_string() }
                    }
                }

                div { class: "gs26-settings-appearance", style: "{card_style}",
                    div { style: "font-size:15px; color:{theme.text_primary}; font-weight:700;", "{section_appearance}" }
                    div { style: "font-size:13px; color:{theme.text_muted}; display:flex; align-items:center; gap:2px;", span { "{theme_title}" } super::info_modal::InfoButton { title: format!("{theme_title}"), body: format!("{theme_desc}") } }
                    super::theme_picker::ThemePicker {
                        title: theme_title.clone(),
                        value: selected_theme.clone(),
                        choices: theme_choices.clone(),
                        onchange: move |value: String| theme_preset.set(value),
                    }
                    super::app_icon_settings::AppIconSetting { language: language.clone() }
                }
            }
            }

            if active_settings_tab.read().as_str() == "map" {
            div { style: "margin-top:12px; {card_style}",
                div { style: "font-size:15px; color:{theme.text_primary}; font-weight:700;", "{section_map}" }
                div { style: "font-size:13px; color:{theme.text_muted}; display:flex; align-items:center; gap:2px;", span { "{units_title}" } super::info_modal::InfoButton { title: format!("{units_title}"), body: format!("{units_desc}") } }
                div { style: "display:flex; align-items:center; gap:12px; flex-wrap:wrap;",
                    button {
                        aria_pressed: metric_enabled,
                        style: if metric_enabled { chip_selected.clone() } else { chip_idle.clone() },
                        onclick: move |_| distance_units_metric.set(true),
                        "{metric_label}"
                    }
                    button {
                        aria_pressed: !metric_enabled,
                        style: if !metric_enabled { chip_selected.clone() } else { chip_idle.clone() },
                        onclick: move |_| distance_units_metric.set(false),
                        "{imperial_label}"
                    }
                    div { style: "font-size:13px; color:{theme.text_secondary};",
                        if metric_enabled { "{metric_hint}" } else { "{imperial_hint}" }
                    }
                }
                div { style: "display:flex; flex-direction:column; gap:8px; margin-top:10px;",
                    div { style: "font-size:13px; color:{theme.text_muted}; display:flex; align-items:center; gap:2px;", span { "{map_header_distance_title}" } super::info_modal::InfoButton { title: format!("{map_header_distance_title}"), body: format!("{map_header_distance_desc}") } }
                    div { style: "display:flex; align-items:center; gap:12px; flex-wrap:wrap;",
                        button {
                            aria_pressed: map_header_distance_visible_value,
                            style: if map_header_distance_visible_value { chip_selected.clone() } else { chip_idle.clone() },
                            onclick: move |_| map_header_distance_visible.set(true),
                            "{map_header_on}"
                        }
                        button {
                            aria_pressed: !map_header_distance_visible_value,
                            style: if !map_header_distance_visible_value { chip_selected.clone() } else { chip_idle.clone() },
                            onclick: move |_| map_header_distance_visible.set(false),
                            "{map_header_off}"
                        }
                    }
                }
                div { style: "display:flex; flex-direction:column; gap:8px; margin-top:10px;",
                    div { style: "font-size:13px; color:{theme.text_muted}; display:flex; align-items:center; gap:2px;", span { "{map_header_altitude_title}" } super::info_modal::InfoButton { title: format!("{map_header_altitude_title}"), body: format!("{map_header_altitude_desc}") } }
                    div { style: "display:flex; align-items:center; gap:12px; flex-wrap:wrap;",
                        button {
                            aria_pressed: map_header_altitude_visible_value,
                            style: if map_header_altitude_visible_value { chip_selected.clone() } else { chip_idle.clone() },
                            onclick: move |_| map_header_altitude_visible.set(true),
                            "{map_header_on}"
                        }
                        button {
                            aria_pressed: !map_header_altitude_visible_value,
                            style: if !map_header_altitude_visible_value { chip_selected.clone() } else { chip_idle.clone() },
                            onclick: move |_| map_header_altitude_visible.set(false),
                            "{map_header_off}"
                        }
                    }
                }
                MapAfterLandingSetting { theme: theme.clone(), chip_selected: chip_selected.clone(), chip_idle: chip_idle.clone() }
                super::searched_area_view::ShareSearchedAreaSetting { theme: theme.clone() }
                div { style: "display:flex; flex-direction:column; gap:8px; margin-top:10px;",
                    div { style: "font-size:13px; color:{theme.text_muted}; display:flex; align-items:center; gap:2px;", span { "{user_location_title}" } super::info_modal::InfoButton { title: format!("{user_location_title}"), body: format!("{user_location_desc}") } }
                    div { style: "display:flex; align-items:center; gap:12px; flex-wrap:wrap;",
                        button {
                            aria_pressed: !user_location_manual_value,
                            style: if !user_location_manual_value { chip_selected.clone() } else { chip_idle.clone() },
                            onclick: move |_| user_location_manual.set(false),
                            "{user_location_sensor_label}"
                        }
                        button {
                            aria_pressed: user_location_manual_value,
                            style: if user_location_manual_value { chip_selected.clone() } else { chip_idle.clone() },
                            onclick: move |_| user_location_manual.set(true),
                            "{user_location_manual_label}"
                        }
                    }
                    div { style: "font-size:12px; color:{theme.text_soft};", "{manual_location_desc}" }
                    div { style: "display:grid; grid-template-columns:repeat(auto-fit, minmax(220px, 1fr)); gap:10px;" ,
                        div { style: "display:flex; flex-direction:column; gap:6px;",
                            div { style: "font-size:13px; color:{theme.text_muted};", "{manual_lat_title}" }
                            // Kept as typed (any partial text); used once it parses.
                            super::form_controls::NumberWithUnit {
                                aria_label: format!("{manual_lat_title}"),
                                input_style: "padding:8px 10px; border-radius:10px; border:1px solid {theme.border}; background:{theme.panel_background_alt}; color:{theme.text_primary}; width:min(100%, 18rem);",
                                value: "{manual_user_lat_value}",
                                placeholder: "31.000000",
                                optional: true,
                                quiet: true,
                                oninput: {
                                    let mut manual_user_lat = manual_user_lat;
                                    move |raw: String| manual_user_lat.set(raw)
                                },
                            }
                        }
                        div { style: "display:flex; flex-direction:column; gap:6px;",
                            div { style: "font-size:13px; color:{theme.text_muted};", "{manual_lon_title}" }
                            // Kept as typed (any partial text); used once it parses.
                            super::form_controls::NumberWithUnit {
                                aria_label: format!("{manual_lon_title}"),
                                input_style: "padding:8px 10px; border-radius:10px; border:1px solid {theme.border}; background:{theme.panel_background_alt}; color:{theme.text_primary}; width:min(100%, 18rem);",
                                value: "{manual_user_lon_value}",
                                placeholder: "-99.000000",
                                optional: true,
                                quiet: true,
                                oninput: {
                                    let mut manual_user_lon = manual_user_lon;
                                    move |raw: String| manual_user_lon.set(raw)
                                },
                            }
                        }
                    }
                    if user_location_manual_value && !manual_location_valid {
                        div { style: "font-size:13px; color:{theme.warning_text};", "{manual_location_invalid}" }
                    }
                }
                div { style: "display:flex; flex-direction:column; gap:8px; margin-top:10px;",
                    div { style: "font-size:13px; color:{theme.text_muted}; display:flex; align-items:center; gap:2px;", span { "{user_heading_title}" } super::info_modal::InfoButton { title: format!("{user_heading_title}"), body: format!("{user_heading_desc}") } }
                    div { style: "display:flex; align-items:center; gap:12px; flex-wrap:wrap;",
                        button {
                            aria_pressed: !user_heading_manual_value,
                            style: if !user_heading_manual_value { chip_selected.clone() } else { chip_idle.clone() },
                            onclick: move |_| user_heading_manual.set(false),
                            "{user_heading_sensor_label}"
                        }
                        button {
                            aria_pressed: user_heading_manual_value,
                            style: if user_heading_manual_value { chip_selected.clone() } else { chip_idle.clone() },
                            onclick: move |_| user_heading_manual.set(true),
                            "{user_heading_manual_label}"
                        }
                    }
                    div { style: "font-size:12px; color:{theme.text_soft};", "{manual_heading_desc}" }
                    div { style: "display:flex; flex-direction:column; gap:6px; max-width:260px;",
                        div { style: "font-size:13px; color:{theme.text_muted};", "{manual_heading_title}" }
                        input {
                            style: "padding:8px 10px; border-radius:10px; border:1px solid {theme.border}; background:{theme.panel_background_alt}; color:{theme.text_primary}; width:min(100%, 18rem);",
                            value: "{manual_user_heading_value}",
                            placeholder: "0.0",
                            oninput: {
                                let mut manual_user_heading = manual_user_heading;
                                move |e| manual_user_heading.set(e.value())
                            }
                        }
                    }
                    if user_heading_manual_value && !manual_heading_valid {
                        div { style: "font-size:13px; color:{theme.warning_text};", "{manual_heading_invalid}" }
                    }
                }
                div { style: "display:flex; flex-direction:column; gap:8px; margin-top:10px;",
                    div { style: "font-size:13px; color:{theme.text_muted}; display:flex; align-items:center; gap:2px;", span { "{prefetch_title}" } super::info_modal::InfoButton { title: format!("{prefetch_title}"), body: format!("{prefetch_desc}") } }
                    div { style: "display:flex; align-items:center; gap:12px; flex-wrap:wrap;",
                        button {
                            aria_pressed: map_prefetch_enabled_value,
                            style: if map_prefetch_enabled_value { chip_selected.clone() } else { chip_idle.clone() },
                            onclick: move |_| map_prefetch_enabled.set(true),
                            "{prefetch_on}"
                        }
                        button {
                            aria_pressed: !map_prefetch_enabled_value,
                            style: if !map_prefetch_enabled_value { chip_selected.clone() } else { chip_idle.clone() },
                            onclick: move |_| map_prefetch_enabled.set(false),
                            "{prefetch_off}"
                        }
                    }
                }
                div { style: "display:grid; grid-template-columns:repeat(auto-fit, minmax(220px, 1fr)); gap:10px; margin-top:10px;",
                    div { style: "display:flex; flex-direction:column; gap:6px;",
                        div { style: "font-size:13px; color:{theme.text_muted}; display:flex; align-items:center; gap:2px;", span { "{prefetch_user_radius_title}" } super::info_modal::InfoButton { title: format!("{prefetch_user_radius_title}"), body: format!("{prefetch_radius_desc} ({radius_unit_label})") } }
                        div { style: "display:flex; align-items:center; gap:8px;",
                            super::form_controls::NumberWithUnit {
                                aria_label: format!("{prefetch_user_radius_title} ({radius_unit_label})"),
                                input_style: "padding:8px 10px; border-radius:10px; border:1px solid {theme.border}; background:{theme.panel_background_alt}; color:{theme.text_primary}; width:160px;",
                                min: "{radius_min_display}",
                                max: "{radius_max_display}",
                                step: "{radius_step_display}",
                                integer: true,
                                value: "{map_prefetch_user_radius_value}",
                                oncommit: {
                                    let mut map_prefetch_user_radius_m = map_prefetch_user_radius_m;
                                    let metric_enabled = metric_enabled;
                                    move |value: Option<f64>| {
                                        let Some(value) = value else { return };
                                        let meters = if metric_enabled {
                                            value.clamp(100.0, 20_000.0) as u32
                                        } else {
                                            (value / 3.280_839_895).round().clamp(100.0, 20_000.0) as u32
                                        };
                                        map_prefetch_user_radius_m.set(meters);
                                    }
                                },
                            }
                            div { style: "font-size:13px; color:{theme.text_secondary}; min-width:24px;", "{radius_unit_label}" }
                        }
                    }
                    div { style: "display:flex; flex-direction:column; gap:6px;",
                        div { style: "font-size:13px; color:{theme.text_muted}; display:flex; align-items:center; gap:2px;", span { "{prefetch_rocket_radius_title}" } super::info_modal::InfoButton { title: format!("{prefetch_rocket_radius_title}"), body: format!("{prefetch_radius_desc} ({radius_unit_label})") } }
                        div { style: "display:flex; align-items:center; gap:8px;",
                            super::form_controls::NumberWithUnit {
                                aria_label: format!("{prefetch_rocket_radius_title} ({radius_unit_label})"),
                                input_style: "padding:8px 10px; border-radius:10px; border:1px solid {theme.border}; background:{theme.panel_background_alt}; color:{theme.text_primary}; width:160px;",
                                min: "{radius_min_display}",
                                max: "{radius_max_display}",
                                step: "{radius_step_display}",
                                integer: true,
                                value: "{map_prefetch_rocket_radius_value}",
                                oncommit: {
                                    let mut map_prefetch_rocket_radius_m = map_prefetch_rocket_radius_m;
                                    let metric_enabled = metric_enabled;
                                    move |value: Option<f64>| {
                                        let Some(value) = value else { return };
                                        let meters = if metric_enabled {
                                            value.clamp(100.0, 20_000.0) as u32
                                        } else {
                                            (value / 3.280_839_895).round().clamp(100.0, 20_000.0) as u32
                                        };
                                        map_prefetch_rocket_radius_m.set(meters);
                                    }
                                },
                            }
                            div { style: "font-size:13px; color:{theme.text_secondary}; min-width:24px;", "{radius_unit_label}" }
                        }
                    }
                }
                div {
                    style: "display:flex; flex-direction:column; gap:6px; margin-top:2px;",
                    div { style: "font-size:13px; color:{theme.text_muted};", "{prefetch_estimate_title}" }
                    div { style: "display:grid; grid-template-columns:minmax(110px, auto) minmax(0, 1fr); gap:4px 12px; align-items:center; max-width:560px;",
                        div { style: "font-size:13px; color:{theme.text_soft};", "{prefetch_estimate_user_label}" }
                        div {
                            id: "gs26-prefetch-user-estimate-text",
                            "data-waiting-text": "{prefetch_estimate_waiting}",
                            style: "font-size:13px; color:{theme.text_primary}; font-family:var(--gs-font-mono); min-width:0;",
                            "{prefetch_estimate_waiting}"
                        }
                        div { style: "font-size:13px; color:{theme.text_soft};", "{prefetch_estimate_rocket_label}" }
                        div {
                            id: "gs26-prefetch-rocket-estimate-text",
                            "data-waiting-text": "{prefetch_estimate_waiting}",
                            style: "font-size:13px; color:{theme.text_primary}; font-family:var(--gs-font-mono); min-width:0;",
                            "{prefetch_estimate_waiting}"
                        }
                        div { style: "font-size:13px; color:{theme.text_soft};", "{prefetch_estimate_combined_label}" }
                        div {
                            id: "gs26-prefetch-combined-estimate-text",
                            "data-waiting-text": "{prefetch_estimate_waiting}",
                            style: "font-size:13px; color:{theme.text_primary}; font-family:var(--gs-font-mono); min-width:0;",
                            "{prefetch_estimate_waiting}"
                        }
                    }
                    div {
                        id: "gs26-prefetch-estimate-warning",
                        style: "display:none; font-size:13px; color:{theme.warning_text};",
                    }
                    if !can_manual_prefetch {
                        div { style: "font-size:13px; color:{theme.text_soft};", "{prefetch_disabled_label}" }
                    }
                    div { style: "display:flex; gap:8px; flex-wrap:wrap; margin-top:8px;",
                        button {
                            disabled: !can_manual_prefetch,
                            style: if can_manual_prefetch { chip_idle.clone() } else { chip_disabled.clone() },
                            onclick: {
                                let prefetch_started_label = prefetch_started_label.clone();
                                move |_| {
                                    on_prefetch_map_tiles.call(());
                                    maintenance_status.set(prefetch_started_label.clone());
                                    confirm_reset.set(false);
                                }
                            },
                            "{prefetch_now_title}"
                        }
                    }
                }
            }
            }

            if active_settings_tab.read().as_str() == "data" {
            div { style: "margin-top:12px; {card_style}",
                div { style: "font-size:15px; color:{theme.text_primary}; font-weight:700; display:flex; align-items:center; gap:2px;", span { "{section_data_filters}" } super::info_modal::InfoButton { title: format!("{section_data_filters}"), body: format!("{data_filters_desc}") } }
                if data_filter_rows.is_empty() {
                    div { style: "font-size:13px; color:{theme.text_muted};", "{data_filter_none_configured}" }
                }
                for row in data_filter_rows.iter().cloned() {
                    super::data_filter_settings::DataFilterGroup {
                        key: "{row.id}",
                        row,
                        data_filter_overrides,
                        language: language.clone(),
                        theme: theme.clone(),
                    }
                }
            }
            }

            if active_settings_tab.read().as_str() == "telemetry" {
            div { style: "margin-top:12px; {card_style}",
                div { style: "font-size:15px; color:{theme.text_primary}; font-weight:700;", "{section_network}" }
                div { style: "font-size:13px; color:{theme.text_muted}; display:flex; align-items:center; gap:2px;", span { "{network_anim_title}" } super::info_modal::InfoButton { title: format!("{network_anim_title}"), body: format!("{network_anim_desc}") } }
                div { style: "display:flex; align-items:center; gap:12px; flex-wrap:wrap;",
                    button {
                        aria_pressed: flow_animation_enabled,
                        style: if flow_animation_enabled { chip_selected.clone() } else { chip_idle.clone() },
                        onclick: move |_| network_flow_animation_enabled.set(true),
                        "{flow_on_label}"
                    }
                    button {
                        aria_pressed: !flow_animation_enabled,
                        style: if !flow_animation_enabled { chip_selected.clone() } else { chip_idle.clone() },
                        onclick: move |_| network_flow_animation_enabled.set(false),
                        "{flow_off_label}"
                    }
                }
                div { style: "display:flex; flex-direction:column; gap:8px; margin-top:10px;",
                    div { style: "font-size:13px; color:{theme.text_muted}; display:flex; align-items:center; gap:2px;", span { "{topology_layout_title}" } super::info_modal::InfoButton { title: format!("{topology_layout_title}"), body: format!("{topology_layout_desc}") } }
                    div { style: "display:flex; align-items:center; gap:12px; flex-wrap:wrap;",
                        button {
                            aria_pressed: !topology_vertical_enabled,
                            style: if !topology_vertical_enabled { chip_selected.clone() } else { chip_idle.clone() },
                            onclick: move |_| network_topology_vertical.set(false),
                            "{topology_columns_label}"
                        }
                        button {
                            aria_pressed: topology_vertical_enabled,
                            style: if topology_vertical_enabled { chip_selected.clone() } else { chip_idle.clone() },
                            onclick: move |_| network_topology_vertical.set(true),
                            "{topology_rows_label}"
                        }
                    }
                }
            }

            div { style: "margin-top:12px; {card_style}",
                div { style: "font-size:15px; color:{theme.text_primary}; font-weight:700; display:flex; align-items:center; gap:2px;", span { "{remote_alert_ack_title}" } super::info_modal::InfoButton { title: format!("{remote_alert_ack_title}"), body: format!("{remote_alert_ack_desc}") } }
                div { style: "display:flex; align-items:center; gap:12px; flex-wrap:wrap; margin-top:10px;",
                    button {
                        aria_pressed: remote_alert_acks_enabled_value,
                        style: if remote_alert_acks_enabled_value { chip_selected.clone() } else { chip_idle.clone() },
                        onclick: move |_| remote_alert_acks_enabled.set(true),
                        "{flow_on_label}"
                    }
                    button {
                        aria_pressed: !remote_alert_acks_enabled_value,
                        style: if !remote_alert_acks_enabled_value { chip_selected.clone() } else { chip_idle.clone() },
                        onclick: move |_| remote_alert_acks_enabled.set(false),
                        "{flow_off_label}"
                    }
                }
                super::alert_review_settings::AlertReviewSettings { theme: theme.clone(), chip_selected: chip_selected.clone(), chip_idle: chip_idle.clone(), on_label: flow_on_label.clone(), off_label: flow_off_label.clone() }
            }

            div { style: "margin-top:12px; {card_style}",
                div { style: "font-size:15px; color:{theme.text_primary}; font-weight:700;", "{section_charts}" }
                div { style: "font-size:13px; color:{theme.text_muted}; display:flex; align-items:center; gap:2px;", span { "{chart_labels_title}" } super::info_modal::InfoButton { title: format!("{chart_labels_title}"), body: format!("{chart_labels_desc}") } }
                div { style: "display:flex; align-items:center; gap:12px; flex-wrap:wrap;",
                    button {
                        aria_pressed: !state_chart_labels_vertical_enabled,
                        style: if !state_chart_labels_vertical_enabled { chip_selected.clone() } else { chip_idle.clone() },
                        onclick: move |_| state_chart_labels_vertical.set(false),
                        "{chart_labels_side}"
                    }
                    button {
                        aria_pressed: state_chart_labels_vertical_enabled,
                        style: if state_chart_labels_vertical_enabled { chip_selected.clone() } else { chip_idle.clone() },
                        onclick: move |_| state_chart_labels_vertical.set(true),
                        "{chart_labels_vertical}"
                    }
                }
                div { style: "display:flex; flex-direction:column; gap:8px; margin-top:10px;",
                    div { style: "font-size:13px; color:{theme.text_muted}; display:flex; align-items:center; gap:2px;", span { "{chart_gap_title}" } super::info_modal::InfoButton { title: format!("{chart_gap_title}"), body: format!("{chart_gap_desc}") } }
                    super::form_controls::NumberWithUnit {
                        aria_label: format!("{chart_gap_title}"),
                        input_style: "padding:8px 10px; border-radius:10px; border:1px solid {theme.border}; background:{theme.panel_background_alt}; color:{theme.text_primary}; width:160px;",
                        min: "0",
                        max: "60000",
                        step: "100",
                        integer: true,
                        value: "{chart_interpolated_gap_ms_value}",
                        oncommit: {
                            let mut chart_interpolated_gap_ms = chart_interpolated_gap_ms;
                            move |value: Option<f64>| {
                                if let Some(value) = value {
                                    chart_interpolated_gap_ms.set(value as u64);
                                }
                            }
                        },
                    }
                }
            }

            div { style: "margin-top:12px; {card_style}",
                div { style: "font-size:15px; color:{theme.text_primary}; font-weight:700;", "{section_calibration}" }
                div { style: "font-size:13px; color:{theme.text_muted}; display:flex; align-items:center; gap:2px;", span { "{calibration_samples_title} — this client" } super::info_modal::InfoButton { title: format!("{calibration_samples_title} — this client"), body: format!("{calibration_samples_desc}") } }
                super::form_controls::NumberWithUnit {
                    aria_label: format!("{calibration_samples_title}"),
                    input_style: "padding:8px 10px; border-radius:10px; border:1px solid {theme.border}; background:{theme.panel_background_alt}; color:{theme.text_primary}; width:140px;",
                    min: "1",
                    max: "5000",
                    step: "1",
                    integer: true,
                    value: "{calibration_capture_sample_count_value}",
                    oncommit: {
                        let mut calibration_capture_sample_count = calibration_capture_sample_count;
                        move |value: Option<f64>| {
                            if let Some(value) = value {
                                calibration_capture_sample_count.set(value as usize);
                            }
                        }
                    },
                }
            }
            }

            if active_settings_tab.read().as_str() == "tools" {
                super::tools_settings::ToolsSettings { theme: theme.clone(), card_style: card_style.clone() }
            }

            if active_settings_tab.read().as_str() == "history" {
                super::history_settings::HistorySettings {
                    telemetry_retention_ms,
                    telemetry_view_window_ms,
                    language: language.clone(),
                    theme: theme.clone(),
                    card_style: card_style.clone(),
                }
            }

            if active_settings_tab.read().as_str() == "maintenance" {
            if super::watch_companion::COMPANION_PLATFORM {
                div { style: "margin-top:12px; {card_style}",
                    super::watch_companion::WatchLinkDiagnostics { theme: theme.clone() }
                }
            }
            div { style: "margin-top:12px; {card_style}",
                div { style: "font-size:15px; color:{theme.text_primary}; font-weight:700;", "{section_storage}" }
                {super::review_details::section(&storage_breakdown_title, storage_breakdown, vec![])}
            }

            div { style: "margin-top:12px; {card_style}",
                div { style: "font-size:15px; color:{theme.text_primary}; font-weight:700;", "{section_logs}" }
                div { style: "display:flex; flex-direction:column; gap:12px;",
                    div { style: "display:flex; flex-direction:column; gap:6px;",
                        div { style: "font-size:13px; color:{theme.text_muted};", "{logs_export_title}" }
                        if log_artifacts.is_empty() {
                            div { style: "font-size:13px; color:{theme.text_soft};", "No logs available." }
                        } else {
                            div { style: "display:flex; flex-direction:column; gap:8px;",
                                for artifact in log_artifacts.iter().cloned() {
                                    div { style: "display:flex; align-items:center; justify-content:space-between; gap:10px; flex-wrap:wrap; padding:10px 12px; border:1px solid {theme.border}; border-radius:12px; background:{theme.panel_background_alt};",
                                        div { style: "font-size:13px; color:{theme.text_primary}; font-family:var(--gs-font-mono);", "{artifact.label}" }
                                        button {
                                            style: chip_idle.clone(),
                                            onclick: {
                                                let artifact = artifact.clone();
                                                let logs_opened_label = logs_opened_label.clone();
                                                move |_| {
                                                    match debug_log::export_log_artifact_for_user(&artifact.id) {
                                                        Ok(()) => {
                                                            debug_log::append(&format!(
                                                                "[settings] debug log export requested artifact={}",
                                                                artifact.id
                                                            ));
                                                            maintenance_status.set(logs_opened_label.clone());
                                                            confirm_reset.set(false);
                                                        }
                                                        Err(err) => maintenance_status.set(err),
                                                    }
                                                }
                                            },
                                            "{logs_export_title}"
                                        }
                                    }
                                }
                            }
                        }
                    }
                    div { style: "display:flex; flex-direction:column; gap:6px;",
                        div { style: "font-size:13px; color:{theme.text_muted}; display:flex; align-items:center; gap:2px;", span { "{logs_clear_title}" } super::info_modal::InfoButton { title: format!("{logs_clear_title}"), body: format!("{logs_clear_desc}") } }
                        div { style: "display:flex; gap:8px; flex-wrap:wrap;",
                            button {
                                style: chip_idle.clone(),
                                onclick: move |_| {
                                    match debug_log::clear_logs() {
                                        Ok(()) => {
                                            maintenance_status.set(logs_cleared_label.clone());
                                            confirm_reset.set(false);
                                        }
                                        Err(err) => maintenance_status.set(err),
                                    }
                                },
                                "{logs_clear_title}"
                            }
                        }
                    }
                }
            }

            div { style: "margin-top:12px; {card_style}",
                div { style: "font-size:15px; color:{theme.text_primary}; font-weight:700;", "{section_cache_control}" }
                div { style: "display:flex; flex-direction:column; gap:12px;",
                    div {
                        id: "gs26-cache-budget-summary",
                        "data-budget-bytes": "{cache_budget_bytes}",
                        "data-measured-bytes": "{measured_cache_bytes}",
                        style: "display:flex; flex-direction:column; gap:6px;",
                        div { style: "font-size:13px; color:{theme.text_muted}; display:flex; align-items:center; gap:2px;", span { "{cache_budget_title}" } super::info_modal::InfoButton { title: format!("{cache_budget_title}"), body: format!("{cache_budget_desc}") } }
                        div { style: "display:flex; align-items:center; gap:8px; flex-wrap:wrap;",
                            super::form_controls::NumberWithUnit {
                                aria_label: format!("{cache_budget_title} (MB)"),
                                input_style: "padding:8px 10px; border-radius:10px; border:1px solid {theme.border}; background:{theme.panel_background_alt}; color:{theme.text_primary}; width:160px;",
                                min: "1",
                                max: "100000",
                                step: "50",
                                integer: true,
                                value: "{cache_budget_mb_value}",
                                oncommit: {
                                    let mut cache_budget_mb = cache_budget_mb;
                                    move |value: Option<f64>| {
                                        if let Some(value) = value {
                                            cache_budget_mb.set(value as u32);
                                        }
                                    }
                                },
                            }
                            div { style: "font-size:13px; color:{theme.text_secondary};", "MB" }
                            div { style: "font-size:13px; color:{theme.text_soft};",
                                "{cache_budget_used_label}: {cache_budget_percent_label}"
                            }
                        }
                        if let Some(warning) = cache_budget_warning.as_ref() {
                            div { style: "font-size:13px; color:{theme.warning_text};", "{warning}" }
                        }
                    }
                    div { style: "display:flex; flex-direction:column; gap:6px;",
                        div { style: "font-size:13px; color:{theme.text_muted}; display:flex; align-items:center; gap:2px;", span { "{data_cache_title}" } super::info_modal::InfoButton { title: format!("{data_cache_title}"), body: format!("{data_cache_desc}") } }
                        div { style: "display:flex; align-items:center; gap:12px; flex-wrap:wrap;",
                            button {
                                aria_pressed: data_cache_enabled_value,
                                style: if data_cache_enabled_value { chip_selected.clone() } else { chip_idle.clone() },
                                onclick: move |_| data_cache_enabled.set(true),
                                "{prefetch_on}"
                            }
                            button {
                                aria_pressed: !data_cache_enabled_value,
                                style: if !data_cache_enabled_value { chip_selected.clone() } else { chip_idle.clone() },
                                onclick: move |_| data_cache_enabled.set(false),
                                "{prefetch_off}"
                            }
                        }
                    }
                    div { style: "display:flex; flex-direction:column; gap:6px;",
                        div { style: "font-size:13px; color:{theme.text_muted}; display:flex; align-items:center; gap:2px;", span { "{tile_cache_title}" } super::info_modal::InfoButton { title: format!("{tile_cache_title}"), body: format!("{tile_cache_desc}") } }
                        div { style: "display:flex; align-items:center; gap:12px; flex-wrap:wrap;",
                            button {
                                aria_pressed: map_tile_cache_enabled_value,
                                style: if map_tile_cache_enabled_value { chip_selected.clone() } else { chip_idle.clone() },
                                onclick: move |_| map_tile_cache_enabled.set(true),
                                "{prefetch_on}"
                            }
                            button {
                                aria_pressed: !map_tile_cache_enabled_value,
                                style: if !map_tile_cache_enabled_value { chip_selected.clone() } else { chip_idle.clone() },
                                onclick: move |_| map_tile_cache_enabled.set(false),
                                "{prefetch_off}"
                            }
                        }
                    }
                    div { style: "display:flex; flex-direction:column; gap:6px;",
                        div { style: "font-size:13px; color:{theme.text_muted}; display:flex; align-items:center; gap:2px;", span { "{clear_current_data_title}" } super::info_modal::InfoButton { title: format!("{clear_current_data_title}"), body: format!("{clear_current_data_desc}") } }
                        div { style: "display:flex; gap:8px; flex-wrap:wrap;",
                            button {
                                style: chip_idle.clone(),
                                onclick: {
                                    let cache_cleared_label = cache_cleared_label.clone();
                                    move |_| {
                                        on_clear_current_data.call(());
                                        maintenance_status.set(cache_cleared_label.clone());
                                        confirm_reset.set(false);
                                    }
                                },
                                "{clear_current_data_title}"
                            }
                        }
                    }
                    div { style: "display:flex; flex-direction:column; gap:6px;",
                        div { style: "font-size:13px; color:{theme.text_muted}; display:flex; align-items:center; gap:2px;", span { "{clear_data_cache_title}" } super::info_modal::InfoButton { title: format!("{clear_data_cache_title}"), body: format!("{clear_data_cache_desc}") } }
                        div { style: "display:flex; gap:8px; flex-wrap:wrap;",
                            button {
                                style: chip_idle.clone(),
                                onclick: {
                                    let cache_cleared_label = cache_cleared_label.clone();
                                    move |_| {
                                        on_clear_data_cache.call(());
                                        maintenance_status.set(cache_cleared_label.clone());
                                        confirm_reset.set(false);
                                    }
                                },
                                if maintenance_status.read().as_str() == cache_cleared_label.as_str() {
                                    "{clear_cache_done_title}"
                                } else {
                                    "{clear_data_cache_title}"
                                }
                            }
                        }
                    }
                    div { style: "display:flex; flex-direction:column; gap:6px;",
                        div { style: "font-size:13px; color:{theme.text_muted}; display:flex; align-items:center; gap:2px;", span { "{clear_data_map_cache_title}" } super::info_modal::InfoButton { title: format!("{clear_data_map_cache_title}"), body: format!("{clear_data_map_cache_desc}") } }
                        div { style: "display:flex; gap:8px; flex-wrap:wrap;",
                            button {
                                style: chip_idle.clone(),
                                onclick: {
                                    let cache_cleared_label = cache_cleared_label.clone();
                                    move |_| {
                                        on_clear_data_and_map_cache.call(());
                                        maintenance_status.set(cache_cleared_label.clone());
                                        confirm_reset.set(false);
                                    }
                                },
                                "{clear_data_map_cache_title}"
                            }
                        }
                    }
                    div { style: "display:flex; flex-direction:column; gap:6px;",
                        div { style: "font-size:13px; color:{theme.text_muted}; display:flex; align-items:center; gap:2px;", span { "{clear_all_caches_title}" } super::info_modal::InfoButton { title: format!("{clear_all_caches_title}"), body: format!("{clear_all_caches_desc}") } }
                        div { style: "display:flex; gap:8px; flex-wrap:wrap;",
                            button {
                                style: chip_idle.clone(),
                                onclick: {
                                    let cache_cleared_label = cache_cleared_label.clone();
                                    move |_| {
                                        on_clear_all_caches.call(());
                                        maintenance_status.set(cache_cleared_label.clone());
                                        confirm_reset.set(false);
                                    }
                                },
                                "{clear_all_caches_title}"
                            }
                        }
                    }
                    div { style: "display:flex; flex-direction:column; gap:6px;",
                        div { style: "font-size:13px; color:{theme.text_muted}; display:flex; align-items:center; gap:2px;", span { "{reset_app_data_title}" } super::info_modal::InfoButton { title: format!("{reset_app_data_title}"), body: format!("{reset_app_data_desc}") } }
                        div { style: "display:flex; gap:8px; flex-wrap:wrap;",
                            button {
                                style: danger_idle.clone(),
                                onclick: move |_| {
                                    confirm_reset.set(true);
                                    maintenance_status.set(String::new());
                                },
                                "{reset_app_data_title}"
                            }
                        }
                    }
                    if !maintenance_status.read().is_empty() {
                        div { style: "font-size:13px; color:{theme.info_text};", "{maintenance_status}" }
                    }
                }
            }
            }

            } // gs26-settings-page
            } else {
                section { class: "gs26-ground-station-settings", "aria-label": "Ground Station settings", style: "display:grid;gap:12px;min-width:0;",
                    if let Some(content) = station_settings.clone() {
                    {content}
                    } else { p { "Connect to a station and open its dashboard to configure shared settings." } }
                    // Footnote: where these settings are kept.
                    p { class: "gs26-settings-footnote",
                        "Shared by every client of this station."
                        super::info_modal::InfoButton { title: "Ground Station settings".to_string(), body: "These settings are saved on the connected ground station and apply to every client.\n\nChanging them needs the matching station permission, and the station's interlocks still apply.".to_string() }
                    }
                }
            }
            if *confirm_reset.read() {
                div {
                    style: "position:fixed; inset:0; z-index:4100; display:flex; align-items:center; justify-content:center; padding:20px; background:rgba(0,0,0,0.45);",
                    onclick: move |_| confirm_reset.set(false),
                    div {
                        style: "width:min(420px, 100%); display:flex; flex-direction:column; gap:10px; padding:16px; border-radius:16px; border:1px solid {theme.warning_border}; background:{theme.panel_background}; box-shadow:0 16px 40px rgba(0,0,0,0.35);",
                        onclick: move |evt| evt.stop_propagation(),
                        div { style: "font-size:15px; color:{theme.text_primary}; font-weight:700;", "{reset_confirm_title}" }
                        div { style: "font-size:13px; color:{theme.text_secondary};", "{reset_confirm_desc}" }
                        div { style: "display:flex; justify-content:flex-end; gap:8px; flex-wrap:wrap; margin-top:4px;",
                            button {
                                style: confirm_idle.clone(),
                                onclick: move |_| confirm_reset.set(false),
                                "{cancel_label}"
                            }
                            button {
                                style: danger_idle.clone(),
                                onclick: move |_| {
                                    on_reset_app_data.call(());
                                    maintenance_status.set(reset_done_label.clone());
                                    confirm_reset.set(false);
                                },
                                "{confirm_action_label}"
                            }
                        }
                    }
                }
            }
        }
    }
}

/// "Switch to Map after landing": when the dashboard is open and the mission
/// phase changes to Landed, the Map tab opens once for that landing.
#[component]
fn MapAfterLandingSetting(theme: ThemeConfig, chip_selected: String, chip_idle: String) -> Element {
    let mut enabled =
        use_signal(|| super::persist::get_or(super::MAP_AFTER_LANDING_STORAGE_KEY, "off") == "on");
    let value = *enabled.read();
    let mut set = move |on: bool| {
        super::persist::set_string(
            super::MAP_AFTER_LANDING_STORAGE_KEY,
            if on { "on" } else { "off" },
        );
        enabled.set(on);
    };
    rsx! {
        div { class: "gs26-setting-map-after-landing", style: "display:flex; flex-direction:column; gap:8px; margin-top:10px;",
            div { style: "font-size:13px; color:{theme.text_muted}; display:flex; align-items:center; gap:2px;", span { "Switch to Map after landing" } super::info_modal::InfoButton { title: format!("Switch to Map after landing"), body: format!("When the dashboard is open and the rocket lands, open the Map tab once.") } }
            div { style: "display:flex; align-items:center; gap:12px; flex-wrap:wrap;",
                button { "aria-pressed": "{value}", style: if value { chip_selected.clone() } else { chip_idle.clone() }, onclick: move |_| set(true), "On" }
                button { "aria-pressed": "{!value}", style: if !value { chip_selected.clone() } else { chip_idle.clone() }, onclick: move |_| set(false), "Off" }
            }
        }
    }
}

fn desktop_keyboard_settings() -> Element {
    #[cfg(all(
        not(target_arch = "wasm32"),
        any(target_os = "macos", target_os = "linux", target_os = "windows")
    ))]
    {
        rsx! {crate::desktop_shortcuts::ShortcutList{}}
    }
    #[cfg(not(all(
        not(target_arch = "wasm32"),
        any(target_os = "macos", target_os = "linux", target_os = "windows")
    )))]
    {
        rsx! {}
    }
}
