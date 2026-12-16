//! Device appearance. The browser never loads the native picker or its pictures.
#[cfg(target_arch = "wasm32")]
use dioxus::prelude::*;

#[cfg(target_arch = "wasm32")]
#[component]
pub(in crate::telemetry_dashboard) fn AppIconSetting(language: String) -> Element {
    let _ = language;
    VNode::empty()
}

#[cfg(not(target_arch = "wasm32"))]
pub(in crate::telemetry_dashboard) use native::AppIconSetting;

#[cfg(not(target_arch = "wasm32"))]
mod native {
    use crate::native_app_icon::{self, ICONS};
    use crate::telemetry_dashboard::localized_copy;
    use base64::Engine;
    use dioxus::prelude::*;
    use std::sync::LazyLock;

    // The picker can close during the system confirmation. The next instance
    // shares that operation and reads its result before accepting another choice.
    #[derive(Clone, Default, PartialEq)]
    enum State {
        #[default]
        Unread,
        Reading,
        Ready(String),
        Applying(String),
        Failed {
            current: Option<String>,
            reason: String,
        },
    }
    impl State {
        fn current(&self) -> Option<&str> {
            match self {
                Self::Ready(id) | Self::Applying(id) => Some(id),
                Self::Failed { current, .. } => current.as_deref(),
                _ => None,
            }
        }
        fn busy(&self) -> bool {
            matches!(self, Self::Reading | Self::Applying(_))
        }
    }

    static STATE: GlobalSignal<State> = Signal::global(State::default);
    static PICTURES: LazyLock<Vec<String>> = LazyLock::new(|| {
        ICONS
            .iter()
            .map(|icon| {
                let png = base64::engine::general_purpose::STANDARD.encode(icon.preview);
                format!("data:image/png;base64,{png}")
            })
            .collect()
    });

    fn read_current() {
        if STATE.peek().busy() {
            return;
        }
        *STATE.write() = State::Reading;
        dioxus::core::spawn_forever(async {
            *STATE.write() = match native_app_icon::current().await {
                Ok(id) => State::Ready(id),
                Err(reason) => State::Failed {
                    current: None,
                    reason,
                },
            };
        });
    }

    fn choose(id: String) {
        let previous = {
            let state = STATE.peek();
            let Some(previous) = state.current() else {
                return;
            };
            if state.busy() || id == previous || native_app_icon::find(&id).is_none() {
                return;
            }
            previous.to_owned()
        };
        *STATE.write() = State::Applying(previous);
        dioxus::core::spawn_forever(async move {
            *STATE.write() = match native_app_icon::apply(&id).await {
                Ok(actual) => State::Ready(actual),
                Err(reason) => State::Failed {
                    current: native_app_icon::current().await.ok(),
                    reason,
                },
            };
        });
    }

    #[component]
    pub(in crate::telemetry_dashboard) fn AppIconSetting(language: String) -> Element {
        use_effect(read_current);
        rsx! { Picker { language, state: STATE.read().clone(), on_select: choose, on_retry: move |_| read_current() } }
    }

    #[component]
    fn Picker(
        language: String,
        state: State,
        on_select: EventHandler<String>,
        on_retry: EventHandler<()>,
    ) -> Element {
        let copy = |en, es, fr| localized_copy(&language, en, es, fr);
        let title = copy("App icon", "Icono de la app", "Icône de l’app");
        let retry = copy("Try again", "Reintentar", "Réessayer");
        let unknown = copy("Unknown", "Desconocido", "Inconnue");
        let current = state.current();
        let unavailable = current.is_none();
        let locked = unavailable || state.busy();
        let platform_note = if cfg!(target_os = "android") {
            Some(copy(
                "A Home Screen shortcut may move.",
                "Un acceso directo de la pantalla de inicio puede moverse.",
                "Un raccourci sur l’écran d’accueil peut se déplacer.",
            ))
        } else if cfg!(target_os = "macos") {
            Some(copy(
                "Shown in the Dock while the app is open.",
                "Se muestra en el Dock mientras la app está abierta.",
                "Affichée dans le Dock lorsque l’app est ouverte.",
            ))
        } else if cfg!(target_os = "windows") {
            Some(copy(
                "Changes the window and taskbar icons.",
                "Cambia los iconos de la ventana y la barra de tareas.",
                "Change les icônes de la fenêtre et de la barre des tâches.",
            ))
        } else {
            None
        };
        let waiting = match &state {
            State::Unread | State::Reading => Some(copy(
                "Reading the device icon…",
                "Leyendo el icono del dispositivo…",
                "Lecture de l’icône de l’appareil…",
            )),
            State::Applying(_) => Some(copy(
                "Changing the app icon…",
                "Cambiando el icono de la app…",
                "Changement de l’icône de l’app…",
            )),
            _ => None,
        };
        rsx! {
            div { class: "gs26-settings-app-icon", "data-app-icon-picker": true,
                strong { "{title}" }
                div { class: "gs26-settings-icon-grid", role: "group", aria_label: title,
                    for (icon_key, (icon, picture)) in crate::telemetry_dashboard::list_keys::keyed(ICONS.iter().zip(PICTURES.iter()), |(icon, _)| icon.id.to_owned()) {
                        button {
                            key: "{icon_key}", r#type: "button", class: "gs26-settings-icon-tile",
                            "data-icon-choice": icon.id,
                            aria_pressed: if current == Some(icon.id) { "true" } else { "false" },
                            aria_disabled: if locked { "true" } else { "false" },
                            disabled: unavailable,
                            onclick: move |_| if !locked { on_select.call(icon.id.to_owned()); },
                            img { src: picture.clone(), alt: "", width: 40, height: 40 }
                            span { {copy(icon.names[0], icon.names[1], icon.names[2])} }
                            if current == Some(icon.id) {
                                span { class: "gs26-settings-icon-check", aria_hidden: "true", "✓" }
                            }
                        }
                    }
                }
                if let Some(note) = platform_note { p { class: "gs-lead", "{note}" } }
                if let Some(reason) = waiting {
                    p { class: "gs-disabled-reason", role: "status", "{reason}" }
                }
                if let State::Failed { reason, .. } = &state {
                    p { class: if unavailable { "gs-disabled-reason gs-notice--warn" } else { "gs-notice--warn" }, role: "status", "{reason}" }
                    if unavailable {
                        span { "{unknown}" }
                        button { r#type: "button", class: "gs-btn gs-btn--ghost", onclick: move |_| on_retry.call(()), "{retry}" }
                    }
                }
            }
        }
    }

    #[cfg(test)]
    mod tests {
        include!("app_icon_settings_tests.rs");
        include!("app_icon_retry_tests.rs");
    }
}
