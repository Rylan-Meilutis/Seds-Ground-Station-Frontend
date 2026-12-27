//! The visual layout editor (Settings → Layout).
//!
//! The editor knows nothing about pages or cards. A [`LayoutTarget`] brings
//! its slots (ordered lists such as "Tabs" or "Dashboard cards"), a catalog of items
//! that can be placed, the current and default arrangement, a preview frame
//! and a save callback. The editor provides drag and drop (mouse, and
//! long-press on touch screens), a (+) picker, removal, move up/down buttons
//! for keyboards and screen readers, a live preview, a save step with a
//! summary of the changes, and a short guide on first use.
//!
//! Adding a target (for example the watch) is: build one more
//! [`LayoutTarget`] in `layout_targets.rs` with its own slots, catalog,
//! preview frame and save callback, and pass it in the list the dashboard
//! gives the editor.
use super::layout::ThemeConfig;
use dioxus::prelude::*;
use serde::Deserialize;

pub(in crate::telemetry_dashboard) const PAGES_TARGET: &str = "pages";
pub(in crate::telemetry_dashboard) const DASHBOARD_TARGET: &str = "dashboard";
pub(in crate::telemetry_dashboard) const DATA_TARGET: &str = "data";

/// One placeable thing: a page, a card, a watch widget.
#[derive(Clone, PartialEq, Debug, Default)]
pub(in crate::telemetry_dashboard) struct EditorItem {
    pub id: String,
    pub label: String,
    /// Picker section ("Telemetry", "Fill System", …).
    pub group: String,
    /// SVG path for a small icon, if the target has icons.
    pub icon: Option<&'static str>,
    /// Fixed in place: cannot be moved or removed (the main dashboard page).
    pub locked: bool,
    /// Preview hint: a wide card, a page with an alert, … (target-defined).
    pub hint: String,
    /// What sort of thing it is; a slot with `accepts` set takes only that
    /// sort (watch data rows, actions, cards, tabs). Empty: any slot.
    pub kind: String,
}

/// An ordered list items are placed in.
#[derive(Clone, PartialEq, Debug, Default)]
pub(in crate::telemetry_dashboard) struct EditorSlot {
    pub title: String,
    pub hint: String,
    pub max: Option<usize>,
    /// At least this many items before Save is allowed.
    pub min: usize,
    /// Only items of this kind (empty: any).
    pub accepts: String,
}

impl EditorSlot {
    pub(super) fn takes(&self, item: &EditorItem) -> bool {
        self.accepts.is_empty() || self.accepts == item.kind
    }
}

/// Item ids per slot, in order.
pub(in crate::telemetry_dashboard) type Arrangement = Vec<Vec<String>>;

/// What a target lays out: plain data, no callbacks.
#[derive(Clone, PartialEq, Debug)]
pub(in crate::telemetry_dashboard) struct LayoutModel {
    pub id: String,
    pub title: String,
    pub slots: Vec<EditorSlot>,
    /// Everything that may be placed. Ids starting with `new:` are templates:
    /// always offered, and each placement gets a fresh id (`new:kind#n`).
    pub catalog: Vec<EditorItem>,
    pub initial: Arrangement,
    pub defaults: Arrangement,
}

/// Something the editor can lay out: its model, preview and save.
#[derive(Clone, PartialEq)]
pub(in crate::telemetry_dashboard) struct LayoutTarget {
    pub model: LayoutModel,
    /// The live preview frame for an arrangement.
    pub preview: Callback<Arrangement, Element>,
    /// Optional details for one placed item (a card's data source, …).
    pub item_details: Option<Callback<String, Element>>,
    pub on_save: Callback<Arrangement>,
}

impl std::ops::Deref for LayoutTarget {
    type Target = LayoutModel;
    fn deref(&self) -> &LayoutModel {
        &self.model
    }
}

impl LayoutModel {
    pub(super) fn item(&self, id: &str) -> Option<EditorItem> {
        let base = template_base(id);
        self.catalog
            .iter()
            .find(|item| item.id == id || item.id == base)
            .cloned()
    }
}

/// `new:telemetry#3` → `new:telemetry`.
pub(in crate::telemetry_dashboard) fn template_base(id: &str) -> &str {
    if id.starts_with("new:") {
        id.split('#').next().unwrap_or(id)
    } else {
        id
    }
}

fn is_template(id: &str) -> bool {
    id.starts_with("new:")
}

fn locked(target: &LayoutModel, id: &str) -> bool {
    target.item(id).is_some_and(|item| item.locked)
}

/// Where an item is: (slot, index).
fn position(arrangement: &Arrangement, id: &str) -> Option<(usize, usize)> {
    arrangement.iter().enumerate().find_map(|(slot, ids)| {
        ids.iter()
            .position(|other| other == id)
            .map(|index| (slot, index))
    })
}

/// Move `id` to `index` of `slot` (index counted without the item itself).
pub(in crate::telemetry_dashboard) fn move_item(
    target: &LayoutModel,
    arrangement: &mut Arrangement,
    id: &str,
    slot: usize,
    index: usize,
) -> bool {
    if slot >= arrangement.len() || locked(target, id) {
        return false;
    }
    if !target
        .item(id)
        .is_some_and(|item| target.slots[slot].takes(&item))
    {
        return false;
    }
    let Some((from_slot, from_index)) = position(arrangement, id) else {
        return false;
    };
    if let Some(max) = target.slots[slot].max
        && slot != from_slot
        && arrangement[slot].len() >= max
    {
        return false;
    }
    let item = arrangement[from_slot].remove(from_index);
    // Locked items stay first in their slot.
    let floor = arrangement[slot]
        .iter()
        .take_while(|other| locked(target, other))
        .count();
    let index = index.clamp(floor, arrangement[slot].len());
    arrangement[slot].insert(index, item);
    (from_slot, from_index) != (slot, index)
}

/// Add a catalog item (or a fresh copy of a template) to the end of `slot`.
pub(in crate::telemetry_dashboard) fn add_item(
    target: &LayoutModel,
    arrangement: &mut Arrangement,
    id: &str,
    slot: usize,
) -> Option<String> {
    if slot >= arrangement.len()
        || target.slots[slot]
            .max
            .is_some_and(|max| arrangement[slot].len() >= max)
    {
        return None;
    }
    if !target
        .item(id)
        .is_some_and(|item| target.slots[slot].takes(&item))
    {
        return None;
    }
    let placed = if is_template(id) {
        let base = template_base(id);
        let mut n = 1;
        while position(arrangement, &format!("{base}#{n}")).is_some() {
            n += 1;
        }
        format!("{base}#{n}")
    } else {
        if position(arrangement, id).is_some() {
            return None;
        }
        id.to_string()
    };
    arrangement[slot].push(placed.clone());
    Some(placed)
}

pub(in crate::telemetry_dashboard) fn remove_item(
    target: &LayoutModel,
    arrangement: &mut Arrangement,
    id: &str,
) -> bool {
    if locked(target, id) {
        return false;
    }
    match position(arrangement, id) {
        Some((slot, index)) => {
            arrangement[slot].remove(index);
            true
        }
        None => false,
    }
}

/// Catalog items `slot` takes that are not placed anywhere, plus every
/// template it takes.
pub(super) fn unplaced(
    target: &LayoutModel,
    arrangement: &Arrangement,
    slot: usize,
) -> Vec<EditorItem> {
    let Some(slot) = target.slots.get(slot) else {
        return Vec::new();
    };
    target
        .catalog
        .iter()
        .filter(|item| {
            slot.takes(item) && (is_template(&item.id) || position(arrangement, &item.id).is_none())
        })
        .cloned()
        .collect()
}

/// Slots below their minimum, as a sentence for the footer.
pub(in crate::telemetry_dashboard) fn missing(
    target: &LayoutModel,
    arrangement: &Arrangement,
) -> Option<String> {
    target.slots.iter().enumerate().find_map(|(index, slot)| {
        let count = arrangement.get(index).map_or(0, Vec::len);
        (count < slot.min).then(|| format!("{} needs at least {}", slot.title, slot.min))
    })
}

/// Plain-language list of what saving would change.
pub(super) fn summarize(
    target: &LayoutModel,
    before: &Arrangement,
    after: &Arrangement,
) -> Vec<String> {
    let label = |id: &str| {
        target
            .item(id)
            .map(|item| item.label)
            .unwrap_or_else(|| id.to_string())
    };
    let slot_title = |slot: usize| {
        target
            .slots
            .get(slot)
            .map(|s| s.title.clone())
            .unwrap_or_default()
    };
    let mut lines = Vec::new();
    for (slot, ids) in after.iter().enumerate() {
        for id in ids {
            match position(before, id) {
                None => lines.push(format!("Add {} to {}", label(id), slot_title(slot))),
                Some((old_slot, _)) if old_slot != slot => {
                    lines.push(format!("Move {} to {}", label(id), slot_title(slot)))
                }
                _ => {}
            }
        }
    }
    for ids in before {
        for id in ids {
            if position(after, id).is_none() {
                lines.push(format!("Remove {}", label(id)));
            }
        }
    }
    for (slot, ids) in after.iter().enumerate() {
        let Some(old) = before.get(slot) else {
            continue;
        };
        let kept_after: Vec<&String> = ids.iter().filter(|id| old.contains(id)).collect();
        let kept_before: Vec<&String> = old.iter().filter(|id| ids.contains(id)).collect();
        if kept_after != kept_before {
            lines.push(format!("Reorder {}", slot_title(slot)));
        }
    }
    lines
}

#[derive(Deserialize)]
struct DropMessage {
    item: String,
    slot: usize,
    index: usize,
}

const GUIDE_KEY: &str = "layout-editor-guide-done";

struct GuideStep {
    focus: &'static str,
    title: &'static str,
    text: &'static str,
}

const GUIDE: [GuideStep; 4] = [
    GuideStep {
        focus: "list",
        title: "Drag to arrange",
        text: "Drag a row by its ⠿ handle. On a phone, press and hold a row, then drag. The ↑ ↓ buttons move one step.",
    },
    GuideStep {
        focus: "add",
        title: "Add with +",
        text: "Tap + Add to pick a page or card that is not shown yet.",
    },
    GuideStep {
        focus: "list",
        title: "Remove with ×",
        text: "Tap × to take an item off. It goes back to the + Add list, nothing is lost.",
    },
    GuideStep {
        focus: "footer",
        title: "Check, then save",
        text: "The preview follows every change. Save shows what will change before anything is saved; Cancel leaves everything as it was.",
    },
];

/// This editor's drag move, on the editor element (it goes with the editor). Run from
/// the element's onmounted, so it is attached whenever the element appears, and again
/// for a new element; the move itself (`__gs26LayoutDndTouchMove`) is in DND_JS.
const TOUCH_MOVE_ATTACH_JS: &str = r#"
(() => {
  const editor = document.getElementById('gs26-layout-editor');
  if (!editor || editor.__gs26DndTouchMove) return;
  editor.__gs26DndTouchMove = true;
  editor.addEventListener('touchmove', (e) => window.__gs26LayoutDndTouchMove?.(e), {capture: true, passive: false});
})();
"#;

const DND_JS: &str = r#"
window.__gs26LayoutDndSend = (m) => { try { dioxus.send(m); } catch (e) {} };
// The drag's touchmove listener is put on the editor element by TOUCH_MOVE_ATTACH_JS
// when that element is mounted (onmounted), so it is there however late it appears.
if (!window.__gs26LayoutDndInstalled) {
  window.__gs26LayoutDndInstalled = true;
  const LONG_PRESS_MS = 350;
  let drag = null;
  const root = () => document.getElementById('gs26-layout-editor');
  const clearMarks = () => { const r = root(); if (r) r.querySelectorAll('[data-ld-drop]').forEach(e => e.removeAttribute('data-ld-drop')); };
  const target = (x, y) => {
    const r = root(); if (!r) return null;
    const kind = drag.row.getAttribute('data-ld-kind') || '';
    const slots = Array.from(r.querySelectorAll('[data-ld-slot]')).filter(s => { const a = s.getAttribute('data-ld-accepts') || ''; return !a || a === kind; });
    let slot = null, best = Infinity;
    for (const s of slots) {
      const b = s.getBoundingClientRect();
      const d = y < b.top ? b.top - y : y > b.bottom ? y - b.bottom : 0;
      const inX = x >= b.left - 40 && x <= b.right + 40;
      const score = d + (inX ? 0 : 10000);
      if (score < best) { best = score; slot = s; }
    }
    if (!slot) return null;
    const items = Array.from(slot.querySelectorAll('[data-ld-item]')).filter(e => e !== drag.row);
    let index = items.length;
    for (let i = 0; i < items.length; i++) { const b = items[i].getBoundingClientRect(); if (y < b.top + b.height / 2) { index = i; break; } }
    return {slot, index, items};
  };
  const begin = () => { drag.active = true; drag.row.setAttribute('data-ld-dragging', 'true'); try { navigator.vibrate && navigator.vibrate(12); } catch (e) {} };
  const move = (x, y) => {
    drag.row.style.transform = `translate(${x - drag.x}px, ${y - drag.y}px)`;
    clearMarks();
    const t = target(x, y); drag.t = t;
    if (!t) return;
    if (t.index < t.items.length) t.items[t.index].setAttribute('data-ld-drop', 'before'); else t.slot.setAttribute('data-ld-drop', 'end');
  };
  const end = (commit) => {
    if (!drag) return;
    clearTimeout(drag.timer);
    const d = drag; drag = null;
    d.row.style.transform = ''; d.row.removeAttribute('data-ld-dragging'); clearMarks();
    if (commit && d.active && d.t) window.__gs26LayoutDndSend({item: d.id, slot: Number(d.t.slot.getAttribute('data-ld-slot')), index: d.t.index});
  };
  document.addEventListener('pointerdown', (e) => {
    const row = e.target.closest && e.target.closest('#gs26-layout-editor [data-ld-item]');
    if (!row || row.hasAttribute('data-ld-locked') || (e.pointerType === 'mouse' && e.button !== 0)) return;
    const handle = !!e.target.closest('[data-ld-handle]');
    if (!handle && e.target.closest('button,input,select,a,label')) return;
    const touch = e.pointerType !== 'mouse';
    drag = {row, id: row.getAttribute('data-ld-item'), x: e.clientX, y: e.clientY, active: false, touch, timer: null, t: null};
    if (touch) drag.timer = setTimeout(() => { if (drag && !drag.active) { begin(); move(drag.x, drag.y); } }, handle ? 150 : LONG_PRESS_MS);
  }, true);
  document.addEventListener('pointermove', (e) => {
    if (!drag) return;
    const dist = Math.hypot(e.clientX - drag.x, e.clientY - drag.y);
    if (!drag.active) { if (drag.touch) { if (dist > 10) end(false); return; } if (dist <= 4) return; begin(); }
    e.preventDefault(); move(e.clientX, e.clientY);
  }, {capture: true, passive: false});
  // Blocking (it holds scrolling while a row is dragged), so it is on the
  // editor alone, attached below: on the document it held every scroll in
  // the app, editor open or not, from the first time the editor opened.
  window.__gs26LayoutDndTouchMove = (e) => {
    if (!drag || !drag.active) return;
    e.preventDefault();
    const t = e.touches[0]; if (t) move(t.clientX, t.clientY);
  };
  document.addEventListener('pointerup', () => end(true), true);
  document.addEventListener('touchend', () => end(true), true);
  document.addEventListener('pointercancel', () => { if (drag && !drag.active) end(false); }, true);
  document.addEventListener('keydown', (e) => { if (e.key === 'Escape') end(false); }, true);
  document.addEventListener('contextmenu', (e) => { if (drag) e.preventDefault(); }, true);
  document.addEventListener('selectstart', (e) => { if (drag && drag.active) e.preventDefault(); }, true);
}
"#;

const EDITOR_CSS: &str = r#"
#gs26-layout-editor{position:fixed;inset:0;z-index:4000;display:flex;flex-direction:column;background:var(--gs26-app-background,#030712);color:var(--gs26-app-text,#edf3ff);font-family:var(--gs-font,inherit)}
#gs26-layout-editor header{display:flex;align-items:center;gap:10px;flex-wrap:wrap;padding:12px 16px;border-bottom:1px solid var(--gs26-border,#334155)}
#gs26-layout-editor header h1{margin:0;font-size:18px;flex:1 1 auto}
.gs26-le-targets{display:flex;gap:6px;flex-wrap:wrap}
@media(max-width:620px){.gs26-le-targets{order:3;flex:1 1 100%;flex-wrap:nowrap;overflow-x:auto}#gs26-layout-editor header{row-gap:8px}}
.gs26-le-targets button[aria-pressed=true]{background:#16354a!important;border-color:#38bdf8!important}
.gs26-le-body{flex:1;min-height:0;overflow:auto;display:grid;grid-template-columns:minmax(0,1fr) minmax(260px,380px);gap:16px;padding:16px;align-content:start}
@media(max-width:820px){.gs26-le-body{grid-template-columns:minmax(0,1fr);padding:12px}}
.gs26-le-slot{margin:0 0 16px;padding:12px;border:1px solid var(--gs26-border,#334155);border-radius:12px;background:var(--gs26-panel-background,#0b1220)}
.gs26-le-slot-head{display:flex;align-items:center;gap:8px;margin-bottom:8px}
.gs26-le-slot-head h2{margin:0;font-size:15px;flex:1}
.gs26-le-slot-head small{color:var(--gs26-text-muted,#94a3b8)}
.gs26-le-list{display:flex;flex-direction:column;gap:6px;min-height:52px;border-radius:10px;padding:2px}
.gs26-le-list[data-ld-drop=end]{box-shadow:inset 0 -3px 0 #38bdf8}
.gs26-le-empty{padding:12px;border:1px dashed var(--gs26-border,#334155);border-radius:10px;color:var(--gs26-text-muted,#94a3b8);font-size:13px;text-align:center}
.gs26-le-row{display:flex;align-items:center;gap:6px;min-height:52px;padding:4px 6px;border:1px solid var(--gs26-border,#334155);border-radius:10px;background:var(--gs26-panel-alt-background,#111a2b);user-select:none;-webkit-user-select:none;-webkit-touch-callout:none;transition:box-shadow .15s}
.gs26-le-row[data-ld-dragging=true]{position:relative;z-index:10;box-shadow:0 12px 28px #000c;border-color:#38bdf8;opacity:.95;transition:none}
.gs26-le-row[data-ld-drop=before]{box-shadow:0 -3px 0 #38bdf8}
.gs26-le-row[data-ld-locked]{opacity:.8}
.gs26-le-handle{display:flex;align-items:center;justify-content:center;width:36px;height:44px;flex:none;color:var(--gs26-text-muted,#94a3b8);cursor:grab;touch-action:none;font-size:20px}
.gs26-le-row[data-ld-locked] .gs26-le-handle{cursor:default;opacity:.35}
.gs26-le-row svg{width:20px;height:20px;flex:none;fill:none;stroke:currentColor;stroke-width:1.5;stroke-linecap:round;stroke-linejoin:round}
.gs26-le-label{flex:1;min-width:0;display:flex;flex-direction:column}
.gs26-le-label span{overflow:hidden;text-overflow:ellipsis;white-space:nowrap;font-size:14px;font-weight:600}
.gs26-le-label small{font-size:11px;color:var(--gs26-text-muted,#94a3b8)}
#gs26-layout-editor .gs26-le-row button{width:40px!important;min-width:40px;padding:0!important;font-size:16px!important}
#gs26-layout-editor .gs26-le-row .gs26-le-remove{color:#fca5a5}
@media(max-width:520px){#gs26-layout-editor .gs26-le-row .gs26-le-step{display:none}}
/* Let enlarged page names use the whole row when the controls need their own line. */
@media(max-width:520px){
 .gs26-le-list{container:page-entries / inline-size}
 @container page-entries (max-width:15em){
  .gs26-le-row:has(>svg){display:grid;grid-template-columns:36px minmax(0,1fr) auto;row-gap:0}
  .gs26-le-row>svg{grid-area:1 / 1;justify-self:center}
  .gs26-le-row:has(>svg) .gs26-le-label{grid-area:1 / 2 / 2 / -1}
  .gs26-le-row:has(>svg) .gs26-le-label span{white-space:normal;overflow:visible;line-height:1.45}
  .gs26-le-row:has(>svg) .gs26-le-handle{grid-area:2 / 1}
  .gs26-le-row:has(>svg) .gs26-le-remove{grid-area:2 / 3}
 }
}
.gs26-le-preview{position:sticky;top:0;align-self:start;padding:12px;border:1px solid var(--gs26-border,#334155);border-radius:12px;background:var(--gs26-panel-background,#0b1220)}
.gs26-le-preview h2{margin:0 0 10px;font-size:13px;text-transform:uppercase;letter-spacing:.08em;color:var(--gs26-text-muted,#94a3b8)}
@media(max-width:820px){.gs26-le-preview{position:static}}
#gs26-layout-editor footer{display:flex;align-items:center;gap:10px;flex-wrap:wrap;padding:12px 16px;border-top:1px solid var(--gs26-border,#334155);background:var(--gs26-panel-background,#0b1220)}
#gs26-layout-editor footer .gs26-le-changes{flex:1 1 200px;font-size:13px;color:var(--gs26-text-muted,#94a3b8)}
#gs26-layout-editor footer .gs26-le-save{background:#0f5132!important;border-color:#22c55e!important}
.gs26-le-modal-backdrop{position:fixed;inset:0;z-index:4100;display:flex;align-items:center;justify-content:center;padding:16px;background:rgba(2,6,23,.72)}
.gs26-le-modal{width:min(560px,100%);max-height:85dvh;overflow:auto;box-sizing:border-box;padding:16px;border-radius:14px;border:1px solid var(--gs26-border,#334155);background:var(--gs26-panel-background,#0b1220);box-shadow:0 20px 48px #000a}
.gs26-le-modal h2{margin:0 0 10px;font-size:17px}
.gs26-le-modal h3{margin:12px 0 6px;font-size:12px;text-transform:uppercase;letter-spacing:.08em;color:var(--gs26-text-muted,#94a3b8)}
.gs26-le-picker{display:grid;grid-template-columns:repeat(auto-fill,minmax(min(200px,100%),1fr));gap:6px}
#gs26-layout-editor .gs26-le-picker button{display:flex;align-items:center;gap:8px;justify-content:flex-start;text-align:left}
.gs26-le-modal ul{margin:0 0 12px;padding-left:20px}.gs26-le-modal li{margin:4px 0;font-size:14px}
.gs26-le-modal .gs26-le-actions{display:flex;justify-content:flex-end;gap:8px;flex-wrap:wrap;margin-top:12px}
[data-guide-focus=true]{outline:3px solid #facc15;outline-offset:4px;border-radius:12px}
.gs26-le-guide{position:fixed;left:50%;bottom:88px;transform:translateX(-50%);z-index:4200;width:min(420px,calc(100% - 24px));box-sizing:border-box;padding:14px 16px;border-radius:14px;border:1px solid #facc15;background:#1c1917;color:#fef9c3;box-shadow:0 16px 40px #000c}
.gs26-le-guide h2{margin:0 0 6px;font-size:16px}.gs26-le-guide p{margin:0 0 10px;font-size:14px;line-height:1.45}
.gs26-le-guide div{display:flex;gap:8px;justify-content:flex-end;align-items:center}.gs26-le-guide small{flex:1;color:#fde68a}
.gs26-le-saved{flex:1;display:flex;flex-direction:column;align-items:center;justify-content:center;gap:12px;padding:24px;text-align:center}
.gs26-le-saved b{font-size:40px;color:#22c55e}
"#;

/// Full-screen editor over Settings. `on_close` returns to Settings.
#[component]
pub(in crate::telemetry_dashboard) fn LayoutEditor(
    targets: Vec<LayoutTarget>,
    start: String,
    theme: ThemeConfig,
    on_close: EventHandler<()>,
) -> Element {
    let start_index = targets.iter().position(|t| t.id == start).unwrap_or(0);
    let mut active = use_signal(|| start_index);
    let mut draft = use_signal(|| {
        targets
            .get(start_index)
            .map(|t| t.initial.clone())
            .unwrap_or_default()
    });
    let mut picker_slot = use_signal(|| None::<usize>);
    let mut details_for = use_signal(|| None::<String>);
    let mut confirming = use_signal(|| false);
    let mut confirm_discard = use_signal(|| false);
    let mut saved = use_signal(|| None::<Vec<String>>);
    let mut guide = use_signal(|| {
        (super::persist::get_string(GUIDE_KEY).as_deref() != Some("done")).then_some(0usize)
    });
    let current = targets.get(*active.read()).cloned();
    // Drag and drop: the page script reports drops; the arrangement lives here.
    let shared_target =
        use_hook(|| std::rc::Rc::new(std::cell::RefCell::new(None::<LayoutTarget>)));
    *shared_target.borrow_mut() = current.clone();
    {
        let shared_target = shared_target.clone();
        use_future(move || {
            let shared_target = shared_target.clone();
            async move {
                let mut eval = document::eval(DND_JS);
                while let Ok(message) = eval.recv::<DropMessage>().await {
                    let Some(target) = shared_target.borrow().clone() else {
                        continue;
                    };
                    let mut next = draft.peek().clone();
                    if move_item(
                        &target,
                        &mut next,
                        &message.item,
                        message.slot,
                        message.index,
                    ) {
                        draft.set(next);
                    }
                }
            }
        });
    }
    let Some(target) = current else {
        return rsx! {};
    };

    let arrangement = draft.read().clone();
    let changes = summarize(&target, &target.initial, &arrangement);
    let dirty = arrangement != target.initial;
    let blocked = missing(&target, &arrangement);
    let guide_step = *guide.read();
    let focus = |key: &str| {
        guide_step
            .is_some_and(|step| GUIDE[step].focus == key)
            .to_string()
    };
    let mut finish_guide = move || {
        super::persist::set_string(GUIDE_KEY, "done");
        guide.set(None);
    };
    let close = move |_| {
        if dirty && saved.read().is_none() {
            confirm_discard.set(true);
        } else {
            on_close.call(());
        }
    };

    rsx! {
        style { {EDITOR_CSS} }
        div {
            id: "gs26-layout-editor",
            class: "gs26-settings",
            onmounted: move |_| {
                let _ = document::eval(TOUCH_MOVE_ATTACH_JS);
            },
            role: "dialog",
            "aria-modal": "true",
            "aria-label": "Layout editor",
            style: "--gs-control-bg:{theme.button_background};--gs-control-border:{theme.button_border};--gs-control-text:{theme.button_text};--gs-field-bg:{theme.panel_background_alt};--gs-field-text:{theme.text_primary};background:{theme.app_background};color:{theme.text_primary};padding:0;",
            header {
                button { r#type: "button", onclick: close, "aria-label": "Back to Settings", "‹ Settings" }
                h1 { "Layout" }
                if targets.len() > 1 {
                    nav { class: "gs26-le-targets", "aria-label": "What to arrange",
                        for (index, other) in targets.iter().enumerate() {
                            button {
                                key: "{other.id}",
                                r#type: "button",
                                "aria-pressed": (index == *active.read()).to_string(),
                                disabled: dirty && index != *active.read(),
                                title: if dirty && index != *active.read() { "Save or cancel first" } else { "" },
                                onclick: {
                                    let initial = other.initial.clone();
                                    move |_| {
                                        active.set(index);
                                        draft.set(initial.clone());
                                        saved.set(None);
                                    }
                                },
                                "{other.title}"
                            }
                        }
                    }
                }
                button { r#type: "button", title: "Show the tips again", "aria-label": "Show tips", onclick: move |_| guide.set(Some(0)), "?" }
            }
            if let Some(lines) = saved.read().clone() {
                div { class: "gs26-le-saved", role: "status",
                    b { "✓" }
                    h2 { style: "margin:0;", "{target.title} saved" }
                    if lines.is_empty() { p { "No changes." } } else {
                        ul { style: "text-align:left;", for (index, line) in lines.iter().enumerate() { li { key: "{index}", "{line}" } } }
                    }
                    div { style: "display:flex;gap:8px;flex-wrap:wrap;justify-content:center;",
                        button { r#type: "button", onclick: move |_| saved.set(None), "Keep editing" }
                        button { r#type: "button", onclick: move |_| on_close.call(()), "Back to Settings" }
                    }
                }
            } else {
                div { class: "gs26-le-body",
                    div { "data-guide-focus": focus("list"),
                        for (slot_index, slot) in target.slots.iter().enumerate() {
                            section { key: "{target.id}-{slot_index}", class: "gs26-le-slot",
                                div { class: "gs26-le-slot-head",
                                    div { style: "flex:1;min-width:0;",
                                        h2 { "{slot.title}" }
                                        small { "{slot.hint}" }
                                    }
                                    button {
                                        r#type: "button",
                                        "data-guide-focus": if slot_index == 0 { focus("add") } else { "false".to_string() },
                                        disabled: slot.max.is_some_and(|max| arrangement.get(slot_index).is_some_and(|ids| ids.len() >= max)),
                                        "aria-label": "Add to {slot.title}",
                                        onclick: move |_| picker_slot.set(Some(slot_index)),
                                        "+ Add"
                                    }
                                }
                                div { class: "gs26-le-list", "data-edge-swipe": "off", "data-ld-slot": "{slot_index}", "data-ld-accepts": "{slot.accepts}", "aria-label": "{slot.title}", role: "list",
                                    if arrangement.get(slot_index).is_none_or(|ids| ids.is_empty()) {
                                        div { class: "gs26-le-empty", "Empty · drag here or use + Add" }
                                    }
                                    for (index, id) in arrangement.get(slot_index).cloned().unwrap_or_default().into_iter().enumerate() {
                                        {
                                            let item = target.item(&id).unwrap_or(EditorItem { id: id.clone(), label: id.clone(), ..Default::default() });
                                            let count = arrangement.get(slot_index).map(|ids| ids.len()).unwrap_or(0);
                                            let other_slot = (target.slots.len() == 2 && slot_index < 2).then(|| 1 - slot_index).filter(|other| target.slots[*other].takes(&item));
                                            let other_title = other_slot.map(|s| target.slots[s].title.clone()).unwrap_or_default();
                                            let first_movable = arrangement.get(slot_index).map(|ids| ids.iter().take_while(|other| locked(&target, other)).count()).unwrap_or(0);
                                            let t_up = target.clone(); let t_down = target.clone(); let t_swap = target.clone(); let t_remove = target.clone();
                                            let (id_up, id_down, id_swap, id_remove, id_details) = (id.clone(), id.clone(), id.clone(), id.clone(), id.clone());
                                            rsx! {
                                                div {
                                                    key: "{id}",
                                                    class: "gs26-le-row",
                                                    role: "listitem",
                                                    "data-ld-item": "{id}",
                                                    "data-ld-kind": "{item.kind}",
                                                    "data-ld-locked": if item.locked { Some("true") } else { None },
                                                    span { class: "gs26-le-handle", "data-ld-handle": "true", "aria-hidden": "true", title: if item.locked { "Fixed" } else { "Drag to move" }, if item.locked { "🔒" } else { "⠿" } }
                                                    if let Some(icon) = item.icon { svg { view_box: "0 0 24 24", "aria-hidden": "true", path { d: icon } } }
                                                    div { class: "gs26-le-label",
                                                        span { "{item.label}" }
                                                        if !item.group.is_empty() { small { "{item.group}" } }
                                                    }
                                                    if target.item_details.is_some() && !item.locked {
                                                        button { r#type: "button", title: "Details", "aria-label": "Details for {item.label}", onclick: move |_| details_for.set(Some(id_details.clone())), "✎" }
                                                    }
                                                    if !item.locked {
                                                        button { r#type: "button", class: "gs26-le-step", disabled: index <= first_movable, title: "Move up", "aria-label": "Move {item.label} up",
                                                            onclick: move |_| { let mut next = draft.read().clone(); if move_item(&t_up, &mut next, &id_up, slot_index, index.saturating_sub(1)) { draft.set(next); } }, "↑" }
                                                        button { r#type: "button", class: "gs26-le-step", disabled: index + 1 >= count, title: "Move down", "aria-label": "Move {item.label} down",
                                                            onclick: move |_| { let mut next = draft.read().clone(); if move_item(&t_down, &mut next, &id_down, slot_index, index + 1) { draft.set(next); } }, "↓" }
                                                        if let Some(other) = other_slot {
                                                            button { r#type: "button", class: "gs26-le-step", title: "Move to {other_title}", "aria-label": "Move {item.label} to {other_title}",
                                                                onclick: move |_| { let mut next = draft.read().clone(); let end = next[other].len(); if move_item(&t_swap, &mut next, &id_swap, other, end) { draft.set(next); } }, "⇄" }
                                                        }
                                                        button { r#type: "button", class: "gs26-le-remove", title: "Remove", "aria-label": "Remove {item.label}",
                                                            onclick: move |_| { let mut next = draft.read().clone(); if remove_item(&t_remove, &mut next, &id_remove) { draft.set(next); } }, "×" }
                                                    }
                                                }
                                            }
                                        }
                                    }
                                }
                            }
                        }
                    }
                    aside { class: "gs26-le-preview", "aria-label": "Preview",
                        h2 { "Preview" }
                        {target.preview.call(arrangement.clone())}
                    }
                }
                footer { "data-guide-focus": focus("footer"),
                    span { class: "gs26-le-changes", role: "status",
                        if let Some(reason) = blocked.clone() { "{reason}" }
                        else if changes.is_empty() { "No changes yet" } else { {format!("{} change{}", changes.len(), if changes.len() == 1 { "" } else { "s" })} }
                    }
                    button { r#type: "button", onclick: {
                        let defaults = target.defaults.clone();
                        move |_| draft.set(defaults.clone())
                    }, "Reset to defaults" }
                    button { r#type: "button", disabled: !dirty, onclick: {
                        let initial = target.initial.clone();
                        move |_| draft.set(initial.clone())
                    }, "Undo all" }
                    button { r#type: "button", class: "gs26-le-save", disabled: !dirty || blocked.is_some(), onclick: move |_| confirming.set(true), "Save…" }
                }
            }
            if let Some(slot) = *picker_slot.read() {
                {
                    let items = unplaced(&target, &arrangement, slot);
                    let mut groups: Vec<String> = Vec::new();
                    for item in &items { if !groups.contains(&item.group) { groups.push(item.group.clone()); } }
                    let slot_title = target.slots.get(slot).map(|s| s.title.clone()).unwrap_or_default();
                    rsx! {
                        div { class: "gs26-le-modal-backdrop", onclick: move |_| picker_slot.set(None),
                            div { class: "gs26-le-modal", role: "dialog", "aria-modal": "true", "aria-label": "Add to {slot_title}", onclick: move |e| e.stop_propagation(),
                                h2 { "Add to {slot_title}" }
                                if items.is_empty() { p { "Everything is already placed." } }
                                for group in groups {
                                    h3 { key: "g-{group}", if group.is_empty() { "Other" } else { "{group}" } }
                                    div { class: "gs26-le-picker",
                                        for item in items.iter().filter(|item| item.group == group).cloned() {
                                            {
                                                let t_add = target.clone();
                                                let id = item.id.clone();
                                                rsx! {
                                                    button { key: "{item.id}", r#type: "button",
                                                        onclick: move |_| { let mut next = draft.read().clone(); if add_item(&t_add, &mut next, &id, slot).is_some() { draft.set(next); } picker_slot.set(None); },
                                                        span { "aria-hidden": "true", "+" }
                                                        if let Some(icon) = item.icon { svg { view_box: "0 0 24 24", "aria-hidden": "true", style: "width:18px;height:18px;fill:none;stroke:currentColor;stroke-width:1.5;", path { d: icon } } }
                                                        span { "{item.label}" }
                                                    }
                                                }
                                            }
                                        }
                                    }
                                }
                                div { class: "gs26-le-actions", button { r#type: "button", onclick: move |_| picker_slot.set(None), "Close" } }
                            }
                        }
                    }
                }
            }
            if let (Some(id), Some(details)) = (details_for.read().clone(), target.item_details) {
                div { class: "gs26-le-modal-backdrop", onclick: move |_| details_for.set(None),
                    div { class: "gs26-le-modal", role: "dialog", "aria-modal": "true", "aria-label": "Details", onclick: move |e| e.stop_propagation(),
                        h2 { {target.item(&id).map(|item| item.label).unwrap_or_default()} }
                        {details.call(id.clone())}
                        div { class: "gs26-le-actions", button { r#type: "button", onclick: move |_| details_for.set(None), "Done" } }
                    }
                }
            }
            if *confirming.read() {
                div { class: "gs26-le-modal-backdrop", onclick: move |_| confirming.set(false),
                    div { class: "gs26-le-modal", role: "alertdialog", "aria-modal": "true", "aria-label": "Save layout", onclick: move |e| e.stop_propagation(),
                        h2 { "Save {target.title}?" }
                        ul { for (index, line) in changes.iter().enumerate() { li { key: "{index}", "{line}" } } }
                        div { class: "gs26-le-actions",
                            button { r#type: "button", onmounted: move |event| async move { let _ = event.data().set_focus(true).await; }, onclick: move |_| confirming.set(false), "Back" }
                            button { r#type: "button", class: "gs26-le-save", onclick: {
                                let on_save = target.on_save;
                                let changes = changes.clone();
                                let arrangement = arrangement.clone();
                                move |_| {
                                    on_save.call(arrangement.clone());
                                    confirming.set(false);
                                    saved.set(Some(changes.clone()));
                                }
                            }, "Save" }
                        }
                    }
                }
            }
            if *confirm_discard.read() {
                div { class: "gs26-le-modal-backdrop", onclick: move |_| confirm_discard.set(false),
                    div { class: "gs26-le-modal", role: "alertdialog", "aria-modal": "true", "aria-label": "Discard changes", onclick: move |e| e.stop_propagation(),
                        h2 { "Discard changes?" }
                        ul { for (index, line) in changes.iter().enumerate() { li { key: "{index}", "{line}" } } }
                        div { class: "gs26-le-actions",
                            button { r#type: "button", onmounted: move |event| async move { let _ = event.data().set_focus(true).await; }, onclick: move |_| confirm_discard.set(false), "Keep editing" }
                            button { r#type: "button", onclick: move |_| { confirm_discard.set(false); on_close.call(()); }, "Discard" }
                        }
                    }
                }
            }
            if let Some(step) = guide_step {
                if saved.read().is_none() {
                    div { class: "gs26-le-guide", role: "dialog", "aria-label": "Layout tips",
                        h2 { "{GUIDE[step].title}" }
                        p { "{GUIDE[step].text}" }
                        div {
                            small { {format!("{} of {}", step + 1, GUIDE.len())} }
                            button { r#type: "button", onclick: move |_| finish_guide(), "Skip" }
                            if step + 1 < GUIDE.len() {
                                button { r#type: "button", onclick: move |_| guide.set(Some(step + 1)), "Next" }
                            } else {
                                button { r#type: "button", onclick: move |_| finish_guide(), "Done" }
                            }
                        }
                    }
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn target() -> LayoutModel {
        let item = |id: &str, locked: bool| EditorItem {
            id: id.into(),
            label: id.to_uppercase(),
            group: "G".into(),
            locked,
            ..Default::default()
        };
        LayoutModel {
            id: "t".into(),
            title: "Pages".into(),
            slots: vec![
                EditorSlot {
                    title: "Top bar".into(),
                    max: Some(3),
                    ..Default::default()
                },
                EditorSlot {
                    title: "More".into(),
                    ..Default::default()
                },
            ],
            catalog: vec![
                item("home", true),
                item("a", false),
                item("b", false),
                item("c", false),
                item("new:card", false),
            ],
            initial: vec![vec!["home".into(), "a".into()], vec!["b".into()]],
            defaults: vec![vec!["home".into()], vec![]],
        }
    }

    #[test]
    fn moves_respect_locked_items_and_slot_limits() {
        let t = target();
        let mut a = t.initial.clone();
        assert!(!move_item(&t, &mut a, "home", 1, 0), "locked stays");
        assert!(move_item(&t, &mut a, "b", 0, 0));
        assert_eq!(
            a[0],
            ["home", "b", "a"],
            "nothing goes before a locked item"
        );
        assert!(!move_item(&t, &mut a, "c", 0, 0), "c is not placed");
        assert_eq!(add_item(&t, &mut a, "c", 0), None, "top bar is full");
        assert_eq!(add_item(&t, &mut a, "c", 1).as_deref(), Some("c"));
        assert_eq!(add_item(&t, &mut a, "c", 1), None, "placed once");
        assert!(move_item(&t, &mut a, "a", 1, 5));
        assert_eq!(a, [vec!["home", "b"], vec!["c", "a"]]);
        assert!(!remove_item(&t, &mut a, "home"));
        assert!(remove_item(&t, &mut a, "c"));
        assert!(unplaced(&t, &a, 1).iter().any(|item| item.id == "c"));
    }

    #[test]
    fn typed_slots_take_only_their_kind_and_minimums_block_save() {
        let kind = |id: &str, kind: &str| EditorItem {
            id: id.into(),
            label: id.into(),
            kind: kind.into(),
            ..Default::default()
        };
        let t = LayoutModel {
            id: "w".into(),
            title: "Watch".into(),
            slots: vec![
                EditorSlot {
                    title: "Data".into(),
                    accepts: "item".into(),
                    min: 1,
                    ..Default::default()
                },
                EditorSlot {
                    title: "Actions".into(),
                    accepts: "action".into(),
                    ..Default::default()
                },
            ],
            catalog: vec![
                kind("alt", "item"),
                kind("Abort", "action"),
                kind("vel", "item"),
            ],
            initial: vec![vec!["alt".into()], vec![]],
            defaults: vec![vec!["alt".into()], vec![]],
        };
        let mut a = t.initial.clone();
        assert!(
            !move_item(&t, &mut a, "alt", 1, 0),
            "data cannot go to actions"
        );
        assert_eq!(add_item(&t, &mut a, "vel", 1), None);
        assert_eq!(
            unplaced(&t, &a, 1)
                .iter()
                .map(|i| i.id.as_str())
                .collect::<Vec<_>>(),
            ["Abort"]
        );
        assert_eq!(
            unplaced(&t, &a, 0)
                .iter()
                .map(|i| i.id.as_str())
                .collect::<Vec<_>>(),
            ["vel"]
        );
        assert_eq!(missing(&t, &a), None);
        remove_item(&t, &mut a, "alt");
        assert_eq!(missing(&t, &a).as_deref(), Some("Data needs at least 1"));
    }

    #[test]
    fn templates_get_fresh_ids_and_summary_lists_each_change() {
        let t = target();
        let mut a = t.initial.clone();
        assert_eq!(
            add_item(&t, &mut a, "new:card", 1).as_deref(),
            Some("new:card#1")
        );
        assert_eq!(
            add_item(&t, &mut a, "new:card", 1).as_deref(),
            Some("new:card#2")
        );
        assert_eq!(t.item("new:card#2").unwrap().label, "NEW:CARD");
        move_item(&t, &mut a, "b", 0, 1);
        remove_item(&t, &mut a, "a");
        let lines = summarize(&t, &t.initial, &a);
        assert!(
            lines.contains(&"Move B to Top bar".to_string()),
            "{lines:?}"
        );
        assert!(lines.contains(&"Remove A".to_string()));
        assert!(lines.iter().any(|l| l.starts_with("Add NEW:CARD to More")));
        let mut reordered = vec![vec!["home".into(), "a".into(), "b".into()], vec![]];
        let before = reordered.clone();
        move_item(&t, &mut reordered, "b", 0, 1);
        assert_eq!(summarize(&t, &before, &reordered), ["Reorder Top bar"]);
        assert!(summarize(&t, &before, &before).is_empty());
    }
}
