//! A press on any card but ABORT counts only if its card is at the same place in
//! the list on release; a touch also if the finger is still on the card.
//!
//! The cards have fixed keys, so a button stays the same command when another
//! card comes or goes. Before that a button belonged to its place: it became
//! another command, and the mouse, pen or space bar that held it sent nothing. A
//! touch belonged to no button: its click goes to the card under the finger.
//! Launch and every other command keep exactly that (recorded from that app in
//! tests/fixtures/actions-press-before.json); ABORT counts wherever its card is.
//! One exception: a held Close of a supply valve is kept if the valve was reported
//! open the whole time. It can do nothing but close.
use super::*;

/// What stands at a place. A place taken by another kind is a new place.
fn kind(item: &PackedItem) -> u8 {
    match item {
        PackedItem::ColdFlow => 0,
        PackedItem::Action(action) if action.cmd == super::super::station_recover::COMMAND => 1,
        PackedItem::Action(action) if super::super::igt::ticket_only(&action.cmd) => 2,
        PackedItem::Action(action) if action.cmd == super::super::radio_reject_test::COMMAND => 3,
        PackedItem::Action(_) => 4,
    }
}

#[derive(Default)]
struct State {
    last: u64,
    sections: BTreeMap<ActionSection, Vec<(u8, u64)>>,
    held: Option<Held>,
}

/// The press that is held: its button, start and place.
struct Held {
    source: String,
    started_ms: f64,
    place: u64,
    /// A disabled card stood at the place since: the browser forgets a held key.
    off: bool,
    /// The button meant Close when the press began and in every drawing since.
    closes: bool,
}

impl Held {
    fn is(&self, source: &str, started_ms: f64) -> bool {
        self.source == source && self.started_ms == started_ms
    }
}

#[derive(Clone, Default)]
pub(super) struct Places(std::rc::Rc<std::cell::RefCell<State>>);

impl Places {
    /// The section's cards with their key and place. A control with its own
    /// dialog starts again at a new place, as before the fixed keys.
    pub(super) fn items<'a>(
        &self,
        section: ActionSection,
        rows: &[ActionLayoutRow<'a>],
    ) -> Vec<(String, u64, PackedItem<'a>)> {
        let state = &mut *self.0.borrow_mut();
        let places = state.sections.entry(section).or_default();
        let items = keyed_items(rows);
        places.truncate(items.len());
        items
            .into_iter()
            .enumerate()
            .map(|(index, (key, item))| {
                let kind = kind(&item);
                if places.get(index).is_none_or(|(old, _)| *old != kind) {
                    state.last += 1;
                    let place = (kind, state.last);
                    match places.get_mut(index) {
                        Some(old) => *old = place,
                        None => places.push(place),
                    }
                }
                let place = places[index].1;
                let key = if kind == 4 {
                    key
                } else {
                    format!("{key}@{place}")
                };
                (key, place, item)
            })
            .collect()
    }

    /// The card at `place` is shown, enabled or not.
    pub(super) fn drawn(&self, place: u64, enabled: bool) {
        if let Some(held) = &mut self.0.borrow_mut().held
            && held.place == place
        {
            held.off |= !enabled;
        }
    }

    /// A press began. Its later events (a pointer also sends mouse events) belong
    /// to the same press and do not move it.
    pub(super) fn pressed(&self, source: &str, press: Option<(f64, bool)>, place: u64) {
        let Some((started_ms, _)) = press else { return };
        let held = &mut self.0.borrow_mut().held;
        if !held
            .as_ref()
            .is_some_and(|held| held.is(source, started_ms))
        {
            *held = Some(Held {
                source: source.into(),
                started_ms,
                place,
                off: false,
                closes: true,
            });
        }
    }

    /// Whether the button with the held press is an enabled Close of a valve that
    /// the station reports as open. Told at the press and at every drawing.
    pub(super) fn valve(&self, source: &str, closes: bool) {
        if let Some(held) = &mut self.0.borrow_mut().held
            && held.source == source
        {
            held.closes &= closes;
        }
    }

    /// Whether it was that the whole time.
    pub(super) fn closes(&self, source: &str) -> bool {
        self.0
            .borrow()
            .held
            .as_ref()
            .is_some_and(|held| held.source == source && held.closes)
    }

    /// Whether the held press is lost: it began at another place than its card
    /// has now, or a key held a place that was switched off in between.
    pub(super) fn lost(&self, source: &str, press: Option<(f64, bool)>, place: u64) -> bool {
        let Some((started_ms, key)) = press else {
            return false;
        };
        self.0.borrow().held.as_ref().is_some_and(|held| {
            held.is(source, started_ms) && (held.place != place || key && held.off)
        })
    }
}
