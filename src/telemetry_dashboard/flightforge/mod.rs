//! Station view of the FlightForge worker protocol. Only the mounted page owns its reads.
mod catalog;
mod run_results;
mod run_units;
mod run_view;
mod settings;

use dioxus::prelude::*;
use gs_sim_core::run::Page;
use serde_json::{Value, json};
use std::{
    future::Future,
    pin::Pin,
    sync::atomic::{AtomicU32, Ordering},
};

pub(crate) type Reply = Pin<Box<dyn Future<Output = Result<Value, String>>>>;

/// A station host supplies an exchange bound to the current session. The local preview
/// supplies an invented peer. Existing stations have no such adapter.
#[derive(Clone, Copy)]
pub(crate) struct Bridge(pub fn(Value) -> Reply);

impl PartialEq for Bridge {
    fn eq(&self, other: &Self) -> bool {
        std::ptr::fn_addr_eq(self.0, other.0)
    }
}

impl Bridge {
    async fn exchange(self, request: Value) -> Result<Value, String> {
        let id = request["id"].clone();
        let reply = (self.0)(request).await?;
        if reply["jsonrpc"] != "2.0" || reply["id"] != id {
            return Err("FlightForge returned a reply for another request.".into());
        }
        Ok(reply)
    }

    /// Each call has its own reply even when two saved runs are read together.
    async fn call(self, method: &str, params: Value) -> Result<Value, String> {
        static NEXT: AtomicU32 = AtomicU32::new(1);
        let id = NEXT.fetch_add(1, Ordering::Relaxed);
        let mut reply = self
            .exchange(json!({"jsonrpc":"2.0", "id":id, "method":method, "params":params}))
            .await?;
        if let Some(error) = reply.get("error") {
            return Err(error["data"]["text"]
                .as_str()
                .or_else(|| error["message"].as_str())
                .unwrap_or("FlightForge refused this request.")
                .to_owned());
        }
        reply
            .get_mut("result")
            .map(Value::take)
            .ok_or_else(|| "FlightForge returned an incomplete reply.".to_owned())
    }
}

/// Optional numbered events from the mounted host. No page polls for progress.
#[derive(Clone, Copy)]
pub(crate) struct Events(pub Signal<Option<Value>>);

#[derive(Clone, Copy, PartialEq, Eq)]
enum Screen {
    New,
    Result,
    Runs,
    Compare,
    Settings,
}

impl Screen {
    const ALL: [Self; 5] = [
        Self::New,
        Self::Result,
        Self::Runs,
        Self::Compare,
        Self::Settings,
    ];
    fn label(self) -> &'static str {
        match self {
            Self::New => "New run",
            Self::Result => "Run and results",
            Self::Runs => "Runs",
            Self::Compare => "Compare",
            Self::Settings => "Settings",
        }
    }
}

#[component]
pub(crate) fn FlightForgeTab(
    view_data: bool,
    run_simulations: bool,
    simulator_settings: bool,
    #[props(default = true)] metric: bool,
) -> Element {
    let mut selected = use_signal(|| Screen::New);
    let screen = *selected.read();
    let bridge = try_consume_context::<Bridge>();
    rsx! {
        section { class: "gs-card gs-fit", aria_label: "FlightForge",
            header { class: "gs-section-header",
                h2 { "FlightForge" }
                span { class: "gs-badge gs-badge--info", "Simulation" }
            }
            if !view_data {
                p { class: "gs-disabled-reason", role: "status", "Permission to view station data is required." }
            } else {
                label { class: "gs-form-row",
                    span { class: "gs-form-label", "FlightForge page" }
                    select { aria_label: "FlightForge page", value: screen.label(),
                        onchange: move |event| {
                            if let Some(choice) = Screen::ALL.into_iter().find(|choice| choice.label() == event.value()) {
                                selected.set(choice);
                            }
                        },
                        for choice in Screen::ALL {
                            option { value: choice.label(), selected: screen == choice, "{choice.label()}" }
                        }
                    }
                }
                h3 { class: "gs-section-label", "{screen.label()}" }
                if bridge.is_none() {
                    p { class: "gs-empty", role: "status", "This station does not provide FlightForge yet." }
                } else if !run_simulations && screen == Screen::New {
                    p { class: "gs-disabled-reason", role: "status", "Run simulations permission is required." }
                } else if screen == Screen::Settings && !simulator_settings {
                    p { class: "gs-disabled-reason", role: "status", "Simulator settings permission is required." }
                } else if let Some(bridge) = bridge {
                    if screen == Screen::Settings {
                        settings::Settings { bridge, metric }
                    } else if screen == Screen::Compare {
                        catalog::Catalog { compare: true, bridge, metric, can_manage: run_simulations }
                    } else if screen == Screen::Runs {
                        catalog::Catalog { compare: false, bridge, metric, can_manage: run_simulations }
                    } else if !run_simulations {
                        p { class: "gs-empty", "No run selected." }
                    }
                }
                if run_simulations {
                    if let Some(bridge) = bridge {
                        RunSession { bridge, screen, metric, on_started: move |_| selected.set(Screen::Result) }
                    }
                }
            }
        }
    }
}

/// Drain requests generated by the presentation crate once. A single task serializes
/// replies with edits made while a read is pending. Unmounting cancels the task.
fn dispatch(bridge: Bridge, mut page: Signal<Page>, mut busy: Signal<bool>) {
    if *busy.peek() {
        return;
    }
    busy.set(true);
    spawn(async move {
        loop {
            let lines = page.write().take_lines();
            if lines.is_empty() {
                break;
            }
            for line in lines {
                let request: Value = match serde_json::from_str(&line) {
                    Ok(request) => request,
                    Err(_) => {
                        page.write().error = Some("The request could not be read.".into());
                        continue;
                    }
                };
                let id = request["id"].clone();
                let reply = match bridge.exchange(request).await {
                    Ok(reply) => reply,
                    Err(text) => json!({"jsonrpc":"2.0", "id":id, "error":{"data":{
                        "code":"transport_error", "text":text, "retry":false
                    }}}),
                };
                page.write().receive(&reply.to_string());
            }
        }
        busy.set(false);
    });
}

#[component]
fn RunSession(
    bridge: Bridge,
    screen: Screen,
    metric: bool,
    on_started: EventHandler<()>,
) -> Element {
    let mut page = use_signal(Page::default);
    let busy = use_signal(|| false);
    let mut opened = use_signal(|| false);
    let events = try_consume_context::<Events>();
    use_effect(use_reactive((&screen,), move |(screen,)| {
        if screen == Screen::New && !*opened.peek() {
            opened.set(true);
            page.set(Page::new("groundstation", "station"));
            dispatch(bridge, page, busy);
        }
    }));
    use_effect(move || {
        if let Some(events) = events
            && let Some(event) = events.0.read().as_ref()
        {
            page.write().receive(&event.to_string());
            dispatch(bridge, page, busy);
        }
    });
    rsx! {
        if screen == Screen::New || screen == Screen::Result {
            run_view::RunView {
                page, results: screen == Screen::Result, metric, loading: *busy.read(),
                on_change: move |_| dispatch(bridge, page, busy),
                on_started: move |_| { dispatch(bridge, page, busy); on_started.call(()); },
            }
        }
    }
}
