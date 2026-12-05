mod answers;
mod ask;
mod keymap;
mod limits;
mod rules;
pub(super) mod store;
mod task;

use crate::modules::hypr::key_combo::Modifiers;

pub(super) use ask::VERBS;
pub(super) use task::Shortcuts;

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub(super) struct LayoutNames {
    pub(super) rules: String,
    pub(super) model: String,
    pub(super) layout: String,
    pub(super) variant: String,
    pub(super) options: String,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) struct Chord {
    pub(super) modifiers: Modifiers,
    pub(super) keycode: u32,
}
