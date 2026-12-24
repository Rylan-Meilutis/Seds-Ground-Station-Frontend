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
        /// The system has no icon control: nothing is shown.
        Unsupported,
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
                Err(reason) if native_app_icon::unsupported(&reason) => State::Unsupported,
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
        // Where the system cannot change the icon, the setting is not offered.
        if state == State::Unsupported {
            return VNode::empty();
        }
        let copy = |en, es, fr| localized_copy(&language, en, es, fr);
        let title = copy("App icon", "Icono de la app", "Icône de l’app");
        let retry = copy("Try again", "Reintentar", "Réessayer");
        let current = state.current();
        let unavailable = current.is_none();
        let locked = unavailable || state.busy();
        let unreadable = matches!(state, State::Failed { current: None, .. });
        // What changes on this platform and what cannot: behind the (i), as
        // for Theme above it, so the card reads like its neighbours.
        let platform_note = if cfg!(target_os = "android") {
            copy(
                "Changes the launcher icon. A Home Screen shortcut may move. A Wear OS watch follows the phone unless it picks its own.",
                "Cambia el icono del lanzador. Un acceso directo de la pantalla de inicio puede moverse. Un reloj Wear OS sigue al teléfono salvo que elija el suyo.",
                "Change l’icône du lanceur. Un raccourci sur l’écran d’accueil peut se déplacer. Une montre Wear OS suit le téléphone sauf si elle choisit la sienne.",
            )
        } else if cfg!(target_os = "ios") {
            copy(
                "Changes the Home Screen icon. iOS confirms the change with its own message. The Apple Watch app keeps its icon.",
                "Cambia el icono de la pantalla de inicio. iOS confirma el cambio con su propio mensaje. La app del Apple Watch conserva su icono.",
                "Change l’icône de l’écran d’accueil. iOS confirme le changement par son propre message. L’app Apple Watch garde son icône.",
            )
        } else if cfg!(target_os = "macos") {
            copy(
                "Shown in the Dock while the app is open. Finder and the Dock after quitting keep the installed icon.",
                "Se muestra en el Dock mientras la app está abierta. Finder y el Dock tras salir conservan el icono instalado.",
                "Affichée dans le Dock lorsque l’app est ouverte. Le Finder et le Dock après fermeture gardent l’icône installée.",
            )
        } else if cfg!(target_os = "windows") {
            copy(
                "Changes the window and taskbar icons and the app’s own shortcuts. Pinned shortcuts stay as Windows keeps them.",
                "Cambia los iconos de la ventana y la barra de tareas y los accesos directos de la app. Los accesos anclados quedan como Windows los guarda.",
                "Change les icônes de la fenêtre et de la barre des tâches et les raccourcis de l’app. Les raccourcis épinglés restent tels que Windows les garde.",
            )
        } else {
            copy(
                "Changes the window icon and the installed launcher entry.",
                "Cambia el icono de la ventana y la entrada instalada del lanzador.",
                "Change l’icône de la fenêtre et l’entrée installée du lanceur.",
            )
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
                div { class: "gs26-settings-app-icon-label",
                    span { "{title}" }
                    super::super::info_modal::InfoButton { title: title.clone(), body: platform_note }
                }
                // A device whose icon cannot be read offers no dead tiles:
                // only the reason and Try again.
                if !unreadable {
                    div { class: "gs26-settings-icon-grid", role: "group", aria_label: title, "data-visual-picker": "app-icon",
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
                }
                if let Some(reason) = waiting {
                    p { class: "gs-disabled-reason", role: "status", "{reason}" }
                }
                if let State::Failed { reason, .. } = &state {
                    p { class: if unavailable { "gs-disabled-reason gs-notice--warn" } else { "gs-notice--warn" }, role: "status", "{reason}" }
                    if unavailable {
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
