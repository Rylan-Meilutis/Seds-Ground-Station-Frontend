//! The header's Tools menu as one data list.
//!
//! Every tool is a row in [`TOOLS`]: its id, label, icon, what it uses while
//! open, its default for each kind of device and whether it is always on.
//! The menu and Settings > Client > Tools both read this list; neither names
//! a tool on its own. Settings switches tools on or off and orders them; the
//! choice is kept on this device.
//!
//! A tool that is off is gone: it is left out of the menu, and the dashboard
//! never mounts its view, so it starts no sensor, location, microphone or
//! timer work (`open`). A tool that needs a compass (Antenna aim) exists
//! only on a device with working motion sensors; elsewhere it has neither a
//! switch nor a menu entry. Change station lives in Settings > Client >
//! Station, not here. Safety controls are never tools: nothing here sends a
//! command or changes the station's state (tests/tools_menu_tests.rs).
use super::*;
use std::collections::BTreeMap;

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) enum Tool {
    ClearGraphs,
    SplitView,
    AntennaAim,
    MicControls,
    Reload,
}

/// What a tool uses while it is open.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) enum Uses {
    Location,
    MotionSensors,
    Microphone,
    Timer,
}

impl Uses {
    pub(crate) fn label(self) -> &'static str {
        match self {
            Uses::Location => "location",
            Uses::MotionSensors => "motion sensors",
            Uses::Microphone => "the microphone",
            Uses::Timer => "a timer",
        }
    }
}

/// "Uses location, motion sensors and a timer while open", or nothing.
pub(crate) fn uses_line(uses: &[Uses]) -> Option<String> {
    let words: Vec<&str> = uses.iter().map(|use_| use_.label()).collect();
    let list = match words.as_slice() {
        [] => return None,
        [one] => one.to_string(),
        [rest @ .., last] => format!("{} and {last}", rest.join(", ")),
    };
    Some(format!("Uses {list} while open"))
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) enum DeviceClass {
    Phone,
    Tablet,
    Desktop,
}

impl DeviceClass {
    fn index(self) -> usize {
        match self {
            DeviceClass::Phone => 0,
            DeviceClass::Tablet => 1,
            DeviceClass::Desktop => 2,
        }
    }
    /// A touch screen whose short side is under 600 CSS px is a phone; a
    /// larger touch screen is a tablet; a mouse or trackpad is a desktop.
    pub(crate) fn from_screen(coarse_pointer: bool, short_side_px: f64) -> Self {
        if !coarse_pointer {
            DeviceClass::Desktop
        } else if short_side_px < 600.0 {
            DeviceClass::Phone
        } else {
            DeviceClass::Tablet
        }
    }
}

pub(crate) struct ToolInfo {
    pub tool: Tool,
    /// Stored id; never shown.
    pub id: &'static str,
    pub label: &'static str,
    /// SVG path, from the app's existing icons.
    pub icon: &'static str,
    pub uses: &'static [Uses],
    /// On by default for a phone, a tablet and a desktop.
    pub default_on: [bool; 3],
    /// Always on, with the reason Settings shows in place of a switch.
    pub always_on: Option<&'static str>,
    /// Offered only where the device has a working compass (motion sensors);
    /// elsewhere neither its switch nor its menu entry exists.
    pub needs_compass: bool,
}

/// The tools, in their default order.
pub(crate) const TOOLS: &[ToolInfo] = &[
    ToolInfo {
        tool: Tool::ClearGraphs,
        id: "clear-graphs",
        label: "Clear all graphs",
        icon: "M3 3v18h18 M5 16l4-7 4 5 6-9",
        uses: &[],
        default_on: [true, true, true],
        always_on: None,
        needs_compass: false,
    },
    ToolInfo {
        tool: Tool::SplitView,
        id: "split-view",
        label: "Split view",
        icon: "M3 4h18v16H3z M9 4v16 M5 8h2 M5 12h2 M5 16h2",
        uses: &[],
        // A phone is never wide enough for two panes.
        default_on: [false, true, true],
        always_on: None,
        needs_compass: false,
    },
    ToolInfo {
        tool: Tool::AntennaAim,
        id: "antenna-aim",
        label: "Antenna aim",
        icon: "M3 9a14 14 0 0 1 18 0 M6 13a9 9 0 0 1 12 0 M9 17a4 4 0 0 1 6 0 M12 21h.01",
        // Device location is used when the device has it.
        uses: &[Uses::MotionSensors, Uses::Location, Uses::Timer],
        default_on: [true, true, true],
        always_on: None,
        needs_compass: true,
    },
    ToolInfo {
        tool: Tool::MicControls,
        id: "mic-controls",
        label: "Mic controls",
        icon: "M9 5a3 3 0 0 1 6 0v7a3 3 0 0 1-6 0z M6 10v2a6 6 0 0 0 12 0v-2 M12 18v4 M8 22h8",
        uses: &[Uses::Microphone],
        default_on: [true, true, true],
        always_on: None,
        needs_compass: false,
    },
    ToolInfo {
        tool: Tool::Reload,
        id: "reload",
        label: "Reload",
        icon: "M3 12a9 9 0 1 0 3-6.7 M3 4v5h5",
        uses: &[],
        default_on: [true, true, true],
        always_on: Some("Always on, to recover the app"),
        needs_compass: false,
    },
];

/// What this device chose; a tool left out of `on` keeps its default.
#[derive(Clone, Default, PartialEq, Debug, Serialize, Deserialize)]
pub(crate) struct Choices {
    #[serde(default)]
    pub order: Vec<String>,
    #[serde(default)]
    pub on: BTreeMap<String, bool>,
}

fn available(info: &ToolInfo, compass: bool) -> bool {
    compass || !info.needs_compass
}

/// The tools this device has, in the chosen order; tools the order does
/// not name (new ones) follow in their default order.
pub(crate) fn ordered(choices: &Choices, compass: bool) -> Vec<&'static ToolInfo> {
    let mut list: Vec<&'static ToolInfo> = Vec::new();
    for id in &choices.order {
        if let Some(info) = TOOLS.iter().find(|info| info.id == id)
            && available(info, compass)
            && !list.iter().any(|seen| seen.id == info.id)
        {
            list.push(info);
        }
    }
    for info in TOOLS {
        if available(info, compass) && !list.iter().any(|seen| seen.id == info.id) {
            list.push(info);
        }
    }
    list
}

pub(crate) fn is_on(info: &ToolInfo, choices: &Choices, class: DeviceClass) -> bool {
    info.always_on.is_some()
        || choices
            .on
            .get(info.id)
            .copied()
            .unwrap_or(info.default_on[class.index()])
}

/// The menu: the tools that are on, in order.
pub(crate) fn menu(choices: &Choices, class: DeviceClass, compass: bool) -> Vec<Tool> {
    ordered(choices, compass)
        .into_iter()
        .filter(|info| is_on(info, choices, class))
        .map(|info| info.tool)
        .collect()
}

/// Whether every tool this device offers is in its default place and state.
pub(crate) fn at_defaults(choices: &Choices, class: DeviceClass, compass: bool) -> bool {
    let defaults = Choices::default();
    let ids = |list: Vec<&'static ToolInfo>| list.iter().map(|info| info.id).collect::<Vec<_>>();
    ids(ordered(choices, compass)) == ids(ordered(&defaults, compass))
        && ordered(choices, compass)
            .iter()
            .all(|info| is_on(info, choices, class) == is_on(info, &defaults, class))
}

/// Switches a tool; always-on tools do not change.
pub(crate) fn switched(choices: &Choices, id: &str, on: bool) -> Choices {
    let mut next = choices.clone();
    if TOOLS
        .iter()
        .any(|info| info.id == id && info.always_on.is_none())
    {
        next.on.insert(id.to_string(), on);
    }
    next
}

/// Moves a tool one place up (`-1`) or down (`1`) in the shown order.
pub(crate) fn moved(choices: &Choices, id: &str, step: isize, compass: bool) -> Choices {
    let mut ids: Vec<&'static str> = ordered(choices, compass).iter().map(|i| i.id).collect();
    let mut next = choices.clone();
    if let Some(at) = ids.iter().position(|seen| *seen == id) {
        let to = at as isize + step;
        if to >= 0 && (to as usize) < ids.len() {
            ids.swap(at, to as usize);
        }
    }
    // Tools this device does not offer keep their place at the end.
    let mut order: Vec<String> = ids.iter().map(|id| id.to_string()).collect();
    for id in &choices.order {
        if !order.contains(id) {
            order.push(id.clone());
        }
    }
    next.order = order;
    next
}

const STORAGE_KEY: &str = "gs26-tools";

fn load() -> Choices {
    persist::get_string(STORAGE_KEY)
        .and_then(|text| serde_json::from_str(&text).ok())
        .unwrap_or_default()
}

pub(crate) static CHOICES: GlobalSignal<Choices> = Signal::global(load);

/// Phone until the screen says otherwise in the phone and tablet apps.
pub(crate) static DEVICE_CLASS: GlobalSignal<DeviceClass> = Signal::global(|| {
    if cfg!(any(target_os = "android", target_os = "ios")) {
        DeviceClass::Phone
    } else {
        DeviceClass::Desktop
    }
});

/// Whether this device has a working compass; false until the probe says so
/// (`use_device_probe`).
pub(crate) static COMPASS: GlobalSignal<bool> = Signal::global(|| false);

/// Listens up to 3 s for one real orientation reading with a heading, then
/// stops. iOS sends readings only after a permission tap, so when none came
/// a touch device that offers that permission counts as having a compass.
/// (Desktop Chrome offers the permission too, but sends readings without it.)
const COMPASS_PROBE: &str = r#"(()=>{
if(typeof DeviceOrientationEvent==='undefined'){dioxus.send(false);return;}
const askable=typeof DeviceOrientationEvent.requestPermission==='function'&&matchMedia('(pointer: coarse)').matches;
let finished=false,timer=null;
const seen=e=>{if([e.beta,e.gamma].every(Number.isFinite)&&((e.absolute===true&&Number.isFinite(e.alpha))||Number.isFinite(e.webkitCompassHeading)))finish(true);};
const finish=found=>{if(finished)return;finished=true;clearTimeout(timer);removeEventListener('deviceorientation',seen);removeEventListener('deviceorientationabsolute',seen);dioxus.send(found);};
addEventListener('deviceorientation',seen);addEventListener('deviceorientationabsolute',seen);
timer=setTimeout(()=>finish(askable),3000);
})();"#;

/// Applies `change` to the current choice and keeps the result. The current
/// value is copied first: a signal still borrowed while it is written panics.
pub(crate) fn update(change: impl FnOnce(&Choices) -> Choices) {
    let current = CHOICES.peek().clone();
    save(change(&current));
}

fn save(next: Choices) {
    if let Ok(text) = serde_json::to_string(&next) {
        persist::set_string(STORAGE_KEY, &text);
        *CHOICES.write() = next;
    }
}

pub(crate) fn reset() {
    persist::_remove(STORAGE_KEY);
    *CHOICES.write() = Choices::default();
}

pub(crate) fn enabled_in(tool: Tool, choices: &Choices, class: DeviceClass, compass: bool) -> bool {
    TOOLS
        .iter()
        .find(|info| info.tool == tool)
        .is_some_and(|info| available(info, compass) && is_on(info, choices, class))
}

/// Whether `tool` is on here. Reading it subscribes the caller.
pub(crate) fn enabled(tool: Tool) -> bool {
    enabled_in(tool, &CHOICES.read(), *DEVICE_CLASS.read(), *COMPASS.read())
}

/// A tool's view or panel opens only while the tool is on, so turning it off
/// also closes it and stops what it started.
pub(crate) fn open(tool: Tool, requested: bool) -> bool {
    requested && enabled(tool)
}

/// Reads once what the device is: its class from the screen (pointer and
/// short side) and whether it has a working compass. The desktop apps have
/// neither a touch screen nor a compass.
pub(crate) fn use_device_probe() {
    use_future(|| async move {
        if !cfg!(any(
            target_arch = "wasm32",
            target_os = "android",
            target_os = "ios"
        )) {
            return;
        }
        let mut probe = document::eval(
            "dioxus.send([matchMedia('(pointer: coarse)').matches, Math.min(screen.width, screen.height)]);",
        );
        if let Ok((coarse, short_side)) = probe.recv::<(bool, f64)>().await {
            let class = DeviceClass::from_screen(coarse, short_side);
            if *DEVICE_CLASS.peek() != class {
                *DEVICE_CLASS.write() = class;
            }
        }
        if let Ok(true) = document::eval(COMPASS_PROBE).recv::<bool>().await {
            *COMPASS.write() = true;
        }
    });
}

/// The Tools menu's entries, in the chosen order. Each entry only opens a
/// local view or changes this app; none sends anything to the station.
#[component]
pub(in crate::telemetry_dashboard) fn ToolsMenuItems(
    split_shown: bool,
    split_on: bool,
    on_split: EventHandler,
    on_antenna_aim: EventHandler,
    on_mic_open: EventHandler,
    reload_button: Element,
) -> Element {
    let tools = menu(&CHOICES.read(), *DEVICE_CLASS.read(), *COMPASS.read());
    let entries = tools.into_iter().filter_map(|tool| TOOLS.iter().find(|info| info.tool == tool)).map(|info| {
        let label = info.label;
        let entry = match info.tool {
            Tool::ClearGraphs => rsx! {
                button {
                    r#type: "button",
                    title: "Clear every graph and exclude earlier data from future resyncs. Recordings are kept.",
                    onclick: move |_| clear_current_dashboard_data_without_reseed(),
                    "{label}"
                }
            },
            Tool::SplitView => rsx! {
                if split_shown {
                    button {
                        r#type: "button",
                        class: "gs26-split-toggle",
                        "aria-pressed": split_on.to_string(),
                        title: if split_on { "Show one tab" } else { "Show two tabs side by side" },
                        onclick: move |_| on_split.call(()),
                        span { class: "gs26-split-icon", "aria-hidden": "true" }
                        "{label}"
                        span { class: "gs26-split-state", "aria-hidden": "true", if split_on { "On" } else { "Off" } }
                    }
                }
            },
            Tool::AntennaAim => rsx! {
                button { r#type: "button", onclick: move |_| on_antenna_aim.call(()), "{label}" }
            },
            Tool::MicControls => rsx! {
                mic_controls::MicControlsToolButton { label, on_open: move |_| on_mic_open.call(()) }
            },
            Tool::Reload => reload_button.clone(),
        };
        (info.id, entry)
    });
    rsx! {
        for (tool_key, entry) in list_keys::keyed(entries, |(id, _)| id.to_string()) { Fragment { key: "{tool_key}", {entry.1} } }
    }
}

#[cfg(test)]
#[path = "tools_menu_tests.rs"]
mod tests;
