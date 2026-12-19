//! The device remembers pane roles, never recording identities or playable sources.
use super::{Choice, View};
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, BTreeSet};

pub(super) const STORAGE_KEY: &str = "gs26_replay_layouts_v1";
pub(super) const PRESETS: [&str; 3] = ["3D + overview", "Cameras + graphs", "Single view"];
pub(super) const MAX_PANES: usize = 32;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub(super) enum Axis {
    Across,
    Down,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub(super) enum Node {
    Pane {
        id: u64,
        view: View,
    },
    Split {
        id: u64,
        axis: Axis,
        percent: u8,
        first: Box<Node>,
        second: Box<Node>,
    },
}

impl Node {
    fn pane(id: u64, view: View) -> Self {
        Self::Pane { id, view }
    }

    fn pair(id: u64, axis: Axis, first: Self, second: Self) -> Self {
        Self::Split {
            id,
            axis,
            percent: 50,
            first: Box::new(first),
            second: Box::new(second),
        }
    }

    pub(super) fn id(&self) -> u64 {
        match self {
            Self::Split { id, .. } | Self::Pane { id, .. } => *id,
        }
    }

    pub(super) fn leaves(&self) -> Vec<(u64, &View)> {
        let mut result = Vec::new();
        self.visit(&mut |node| {
            if let Self::Pane { id, view } = node {
                result.push((*id, view));
            }
        });
        result
    }

    fn visit<'a>(&'a self, f: &mut impl FnMut(&'a Self)) {
        f(self);
        if let Self::Split { first, second, .. } = self {
            first.visit(f);
            second.visit(f);
        }
    }

    fn find_mut(&mut self, target: u64) -> Option<&mut Self> {
        if self.id() == target {
            return Some(self);
        }
        match self {
            Self::Pane { .. } => None,
            Self::Split { first, second, .. } => {
                first.find_mut(target).or_else(|| second.find_mut(target))
            }
        }
    }

    pub(super) fn set_view(&mut self, target: u64, new_view: View) {
        if let Some(Self::Pane { view, .. }) = self.find_mut(target) {
            *view = new_view;
        }
    }

    pub(super) fn resize(&mut self, split: u64, value: u8) {
        if let Some(Self::Split { percent, .. }) = self.find_mut(split) {
            *percent = value.clamp(5, 95);
        }
    }

    pub(super) fn parent(&self, pane: u64) -> Option<(u64, Axis, u8, bool)> {
        if let Self::Split {
            id,
            axis,
            percent,
            first,
            second,
        } = self
        {
            if first.id() == pane || second.id() == pane {
                return Some((*id, *axis, *percent, first.id() == pane));
            }
            return first.parent(pane).or_else(|| second.parent(pane));
        }
        None
    }

    fn next_id(&self) -> u64 {
        let mut largest = 0;
        self.visit(&mut |node| largest = largest.max(node.id()));
        largest + 1
    }

    pub(super) fn split(&mut self, pane: u64, axis: Axis, view: View) -> Option<u64> {
        if self.leaves().len() >= MAX_PANES {
            return None;
        }
        let new_id = self.next_id();
        let slot = self.find_mut(pane)?;
        if !matches!(slot, Self::Pane { .. }) {
            return None;
        }
        *slot = Self::pair(new_id + 1, axis, slot.clone(), Self::pane(new_id, view));
        Some(new_id)
    }

    pub(super) fn remove(&mut self, pane: u64) -> Option<u64> {
        let (parent, _, _, first) = self.parent(pane)?;
        let slot = self.find_mut(parent)?;
        let Self::Split {
            first: left,
            second: right,
            ..
        } = slot
        else {
            return None;
        };
        let sibling = if first { right } else { left };
        let selected = sibling.leaves().first()?.0;
        *slot = (**sibling).clone();
        Some(selected)
    }

    fn valid(&self) -> bool {
        let mut ids = BTreeSet::new();
        let mut valid = true;
        self.visit(&mut |node| {
            valid &= node.id() > 0 && node.id() < u64::MAX / 2 && ids.insert(node.id());
            match node {
                Self::Split { percent, .. } => valid &= (5..=95).contains(percent),
                Self::Pane {
                    view: View::Camera(role),
                    ..
                } => {
                    valid &= safe_camera_role(role);
                }
                Self::Pane { .. } => {}
            }
        });
        valid && ids.len() < MAX_PANES * 2
    }
}

fn safe_camera_role(role: &str) -> bool {
    let Some((kind, stream)) = role.split_once(':') else {
        return false;
    };
    matches!(kind, "camera" | "program")
        && !stream.is_empty()
        && stream.len() <= 64
        && stream
            .bytes()
            .all(|v| v.is_ascii_alphanumeric() || matches!(v, b'-' | b'_'))
}

pub(super) fn safe_view(view: &View) -> bool {
    !matches!(view, View::Camera(role) if !safe_camera_role(role))
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub(super) enum Phone {
    #[default]
    Stack,
    Swipe,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub(super) struct Layout {
    pub tree: Node,
    pub selected: u64,
    pub phone: Phone,
    #[serde(default)]
    pub secondary_camera_shown: bool,
}

impl Layout {
    fn valid(&self) -> bool {
        self.tree.valid()
            && self
                .tree
                .leaves()
                .iter()
                .any(|(id, _)| *id == self.selected)
    }

    pub(super) fn set_camera(&mut self, role: &str, show: bool, choices: &[Choice]) {
        let view = View::Camera(role.to_owned());
        if !available(choices).any(|v| v == &view) {
            return;
        }
        let matching: Vec<_> = self
            .tree
            .leaves()
            .into_iter()
            .filter(|(_, current)| *current == &view)
            .map(|(id, _)| id)
            .collect();
        if show {
            // A phone preset may already contain this feed in a collapsed pane.
            let Some(id) = matching
                .first()
                .copied()
                .or_else(|| self.tree.split(self.selected, Axis::Down, view))
            else {
                return;
            };
            self.selected = id;
            self.secondary_camera_shown |= id == 2;
        } else {
            if matching.is_empty() {
                return;
            }
            for id in matching {
                if let Some(sibling) = self.tree.remove(id) {
                    if self.selected == id {
                        self.selected = sibling;
                    }
                } else {
                    // The recording stays open when its last video is hidden.
                    let fallback = available(choices)
                        .find(|v| !matches!(v, View::Camera(_)))
                        .cloned()
                        .unwrap_or(View::Sensors);
                    self.tree.set_view(id, fallback);
                }
            }
        }
    }

    pub(super) fn page(&mut self, step: i8) {
        let panes = self.tree.leaves();
        if let Some(index) = panes.iter().position(|(id, _)| *id == self.selected) {
            self.selected = panes
                [(index as isize + isize::from(step)).clamp(0, panes.len() as isize - 1) as usize]
                .0;
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub(super) enum Selection {
    Preset(usize),
    Named(String),
}

impl Selection {
    pub(super) fn label(&self) -> &str {
        match self {
            Self::Preset(index) => PRESETS.get(*index).copied().unwrap_or(PRESETS[2]),
            Self::Named(name) => name,
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub(super) struct Library {
    pub selection: Selection,
    pub layout: Layout,
    pub named: BTreeMap<String, Layout>,
}

pub(super) fn available(choices: &[Choice]) -> impl Iterator<Item = &View> {
    choices
        .iter()
        .filter(|c| c.unavailable.is_none() && safe_view(&c.view))
        .map(|c| &c.view)
}

impl Library {
    pub(super) fn first(choices: &[Choice]) -> Self {
        let has = |view: View| available(choices).any(|v| v == &view);
        let camera = available(choices).any(|v| matches!(v, View::Camera(_))) && has(View::Graphs);
        let preset = if camera && matches!(available(choices).next(), Some(View::Camera(_))) {
            1
        } else if has(View::Flight) && has(View::Overview) {
            0
        } else if camera {
            1
        } else {
            2
        };
        Self {
            selection: Selection::Preset(preset),
            layout: preset_layout(preset, choices),
            named: BTreeMap::new(),
        }
    }

    pub(super) fn choose(&mut self, selection: Selection, choices: &[Choice]) {
        self.layout = match &selection {
            Selection::Preset(i) if *i < PRESETS.len() => {
                let mut layout = preset_layout(*i, choices);
                layout.phone = self.layout.phone;
                layout
            }
            Selection::Named(name) => match self.named.get(name) {
                Some(layout) => layout.clone(),
                None => return,
            },
            _ => return,
        };
        self.selection = selection;
    }

    pub(super) fn save_named(&mut self, name: &str, draft: Layout) {
        let name = name.trim().to_owned();
        if self.name_available(&name) && valid_name(&name) && draft.valid() {
            self.named.insert(name.clone(), draft.clone());
            self.selection = Selection::Named(name);
            self.layout = draft;
        }
    }

    pub(super) fn name_available(&self, name: &str) -> bool {
        let name = name.trim();
        !PRESETS.contains(&name)
            && (!self.named.contains_key(name)
                || matches!(&self.selection, Selection::Named(current) if current == name))
    }

    pub(super) fn decode(raw: &str) -> Option<Self> {
        if raw.len() > 1_048_576 {
            return None;
        }
        let library: Self = serde_json::from_str(raw).ok()?;
        let known = match &library.selection {
            Selection::Preset(i) => *i < PRESETS.len(),
            Selection::Named(n) => library.named.contains_key(n),
        };
        (known
            && library.layout.valid()
            && library
                .named
                .iter()
                .all(|(n, l)| valid_name(n) && l.valid()))
        .then_some(library)
    }
}

pub(super) fn valid_name(name: &str) -> bool {
    !name.trim().is_empty() && name.chars().count() <= 80 && !name.chars().any(char::is_control)
}

pub(super) fn preset_layout(index: usize, choices: &[Choice]) -> Layout {
    let tree = match index {
        0 => Node::pair(
            3,
            Axis::Down,
            Node::pane(1, View::Flight),
            Node::pane(2, View::Overview),
        ),
        1 => {
            let mut cameras = available(choices).filter(|v| matches!(v, View::Camera(_)));
            let first = Node::pane(
                1,
                cameras
                    .next()
                    .cloned()
                    .unwrap_or_else(|| View::Camera("program:main".into())),
            );
            let feeds = if let Some(next) = cameras.next() {
                Node::pair(4, Axis::Down, first, Node::pane(2, next.clone()))
            } else {
                first
            };
            Node::pair(5, Axis::Across, feeds, Node::pane(3, View::Graphs))
        }
        _ => Node::pane(
            1,
            available(choices).next().cloned().unwrap_or(View::Flight),
        ),
    };
    Layout {
        tree,
        selected: 1,
        phone: Phone::Stack,
        secondary_camera_shown: false,
    }
}

pub(super) fn caption(view: &View, choices: &[Choice]) -> String {
    if let Some(choice) = choices.iter().find(|choice| &choice.view == view) {
        return choice.label.clone();
    }
    match view {
        View::Flight => "3D flight",
        View::Overview => "System overview",
        View::Sensors => "Sensors",
        View::Valves => "Valves",
        View::Graphs => "Report graphs",
        View::Camera(_) => "Saved camera",
    }
    .into()
}
