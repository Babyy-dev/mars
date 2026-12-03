use std::path::PathBuf;

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub(super) enum Group {
    Mars,
    Apps,
    System,
}

impl Group {
    pub(super) const ALL: [Group; 3] = [Group::Mars, Group::Apps, Group::System];

    #[must_use]
    pub(super) fn as_str(self) -> &'static str {
        match self {
            Group::Mars => "mars",
            Group::Apps => "apps",
            Group::System => "system",
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum RowKind {
    Feature,
    Core,
    Shell,
    App,
    System,
}

impl RowKind {
    #[must_use]
    pub(super) fn as_str(self) -> &'static str {
        match self {
            RowKind::Feature => "feature",
            RowKind::Core => "core",
            RowKind::Shell => "shell",
            RowKind::App => "app",
            RowKind::System => "system",
        }
    }

    #[must_use]
    pub(super) fn group(self) -> Group {
        match self {
            RowKind::Feature | RowKind::Core | RowKind::Shell => Group::Mars,
            RowKind::App => Group::Apps,
            RowKind::System => Group::System,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum State {
    On,
    Off,
    Always,
}

impl State {
    #[must_use]
    pub(super) fn as_str(self) -> &'static str {
        match self {
            State::On => "on",
            State::Off => "off",
            State::Always => "always",
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Action {
    Quit,
    ForceQuit,
    Restart,
}

impl Action {
    #[must_use]
    pub(super) fn as_str(self) -> &'static str {
        match self {
            Action::Quit => "quit",
            Action::ForceQuit => "force_quit",
            Action::Restart => "restart",
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub(super) struct Account {
    pub id: String,
    pub name: String,
    pub cgroup: Option<PathBuf>,
    pub pids: Vec<u32>,
    pub state: State,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub(super) struct Row {
    pub id: String,
    pub kind: RowKind,
    pub name: String,
    pub glyph: String,
    pub icon: String,
    pub page: Option<String>,
    pub cgroups: Vec<PathBuf>,
    pub counted_elsewhere: Vec<PathBuf>,
    pub busy_units_of: Option<PathBuf>,
    pub units: Vec<String>,
    pub state: State,
    pub switchable: bool,
    pub requires: Vec<String>,
    pub actions: Vec<Action>,
    pub accounts: Vec<Account>,
    pub pids: Vec<u32>,
    pub counted_in: Option<&'static str>,
    pub detail: Option<String>,
}

impl Row {
    #[must_use]
    pub(super) fn plain(id: String, kind: RowKind, name: String) -> Row {
        Row {
            id,
            kind,
            name,
            glyph: String::new(),
            icon: String::new(),
            page: None,
            cgroups: Vec::new(),
            counted_elsewhere: Vec::new(),
            busy_units_of: None,
            units: Vec::new(),
            state: State::Always,
            switchable: false,
            requires: Vec::new(),
            actions: Vec::new(),
            accounts: Vec::new(),
            pids: Vec::new(),
            counted_in: None,
            detail: None,
        }
    }

    pub(super) fn add_unit(&mut self, unit: &str, cgroup: PathBuf) {
        self.units.push(unit.to_string());
        self.cgroups.push(cgroup);
    }
}
