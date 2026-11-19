use super::density;
use super::geometry::Point;
use super::layout::Layout;
use super::output::{Mode, Output};
use super::screen::{Colour, Screen, Use, Workspaces};

const SMOOTH_VRR: i64 = 3;
const STEADY_VRR: i64 = 0;
const TRUE_TO_LIFE_CM: &str = "edid";
const HDR_CM: &str = "hdr";
const FIRST_WORKSPACE: u8 = 1;
const WORKSPACE_HANDLES: &str = "mars_arrangement_workspaces";
const INDENT: &str = "    ";
const PLAIN_PRESET: &str = "srgb";

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Lid {
    Open,
    Shut,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Purpose {
    Now(Lid),
    AtLogin,
}

#[derive(Clone, Debug, PartialEq)]
enum Lua {
    Text(String),
    Number(f64),
    Whole(i64),
    Flag(bool),
}

impl Lua {
    fn source(&self) -> String {
        match self {
            Lua::Text(text) => quoted(text),
            Lua::Number(number) => number.to_string(),
            Lua::Whole(whole) => whole.to_string(),
            Lua::Flag(flag) => flag.to_string(),
        }
    }
}

fn quoted(text: &str) -> String {
    let mut quoted = String::with_capacity(text.len() + 2);
    quoted.push('"');
    for character in text.chars() {
        if matches!(character, '"' | '\\') {
            quoted.push('\\');
        }
        quoted.push(character);
    }
    quoted.push('"');
    quoted
}

#[derive(Clone, Debug, PartialEq)]
enum Look {
    Dark,
    Picture(Picture),
}

#[derive(Clone, Debug, PartialEq)]
struct Picture {
    mode: Mode,
    at: Point,
    scale: f64,
    transform: u8,
    mirror_of: Option<String>,
    ten_bit: bool,
    colour_preset: &'static str,
    with_a_profile: bool,
}

#[derive(Clone, Debug, PartialEq)]
pub(super) struct MonitorRule {
    pub output: String,
    fields: Vec<(&'static str, Lua)>,
    look: Look,
}

fn picture_of(screen: &Screen, mirror_of: Option<&str>) -> Picture {
    Picture {
        mode: screen.mode,
        at: screen.at,
        scale: screen.scale,
        transform: screen.rotation.transform(),
        mirror_of: mirror_of.map(String::from),
        ten_bit: screen.depth.bits() == 10,
        colour_preset: colour_management(screen).unwrap_or(PLAIN_PRESET),
        with_a_profile: screen.profile.is_some(),
    }
}

impl Picture {
    fn shown_by(&self, output: &Output, all: &[Output]) -> bool {
        let Some(live) = output.live(all) else {
            return false;
        };
        let placed = self.mirror_of.is_some() || self.at == live.at;
        !self.with_a_profile
            && placed
            && self.mode.shown_as(&live.mode)
            && density::same_scale(self.scale, live.scale)
            && self.transform == live.transform
            && self.mirror_of == live.mirror_of
            && self.ten_bit == live.ten_bit
            && self.colour_preset == live.colour_preset
    }
}

impl MonitorRule {
    fn all_fields(&self) -> Vec<(&'static str, Lua)> {
        let mut all = vec![("output", Lua::Text(self.output.clone()))];
        all.extend(self.fields.iter().cloned());
        all
    }

    #[must_use]
    pub(super) fn inline(&self) -> String {
        let fields: Vec<String> = self
            .all_fields()
            .iter()
            .map(|(key, value)| format!("{key} = {}", value.source()))
            .collect();
        format!("hl.monitor({{ {} }})", fields.join(", "))
    }

    #[must_use]
    pub(super) fn block(&self) -> String {
        let fields: Vec<String> = self
            .all_fields()
            .iter()
            .map(|(key, value)| format!("{INDENT}{key} = {}", value.source()))
            .collect();
        format!("hl.monitor({{\n{}\n}})", fields.join(",\n"))
    }

    #[must_use]
    pub(super) fn shows_a_picture(&self) -> bool {
        self.look != Look::Dark
    }

    #[must_use]
    pub(super) fn mirrors(&self) -> bool {
        matches!(&self.look, Look::Picture(picture) if picture.mirror_of.is_some())
    }

    #[must_use]
    pub(super) fn already_in_effect(&self, all: &[Output]) -> bool {
        let Some(output) = all.iter().find(|output| output.name == self.output) else {
            return false;
        };
        match &self.look {
            Look::Dark => output.disabled,
            Look::Picture(picture) => picture.shown_by(output, all),
        }
    }

    #[must_use]
    pub(super) fn differs_beyond_vrr(&self, other: &MonitorRule) -> bool {
        let without_vrr = |rule: &MonitorRule| {
            rule.all_fields()
                .into_iter()
                .filter(|(key, _)| *key != "vrr")
                .collect::<Vec<_>>()
        };
        without_vrr(self) != without_vrr(other)
    }
}

pub(super) type WorkspaceOwners = Vec<(u8, String)>;

#[derive(Clone, Debug, PartialEq)]
pub(super) struct Rules {
    pub monitors: Vec<MonitorRule>,
    pub workspaces: WorkspaceOwners,
}

fn lit_rule(screen: &Screen) -> Vec<(&'static str, Lua)> {
    let mut fields = vec![
        ("mode", Lua::Text(screen.mode.to_string())),
        (
            "position",
            Lua::Text(format!("{}x{}", screen.at.x, screen.at.y)),
        ),
        ("scale", Lua::Number(screen.scale)),
        (
            "transform",
            Lua::Whole(i64::from(screen.rotation.transform())),
        ),
    ];
    fields.extend(picture_fields(screen));
    fields
}

fn picture_fields(screen: &Screen) -> Vec<(&'static str, Lua)> {
    let mut fields = vec![
        (
            "vrr",
            Lua::Whole(if screen.smooth {
                SMOOTH_VRR
            } else {
                STEADY_VRR
            }),
        ),
        ("bitdepth", Lua::Whole(i64::from(screen.depth.bits()))),
    ];
    if let Some(cm) = colour_management(screen) {
        fields.push(("cm", Lua::Text(cm.into())));
    }
    if let Some(profile) = screen.profile.as_ref().and_then(|path| path.to_str()) {
        fields.push(("icc", Lua::Text(profile.into())));
    }
    fields
}

fn colour_management(screen: &Screen) -> Option<&'static str> {
    if screen.hdr {
        Some(HDR_CM)
    } else if screen.colour == Colour::TrueToLife {
        Some(TRUE_TO_LIFE_CM)
    } else {
        None
    }
}

fn lit(screen: &Screen) -> MonitorRule {
    MonitorRule {
        output: screen.connector.clone(),
        fields: lit_rule(screen),
        look: Look::Picture(picture_of(screen, None)),
    }
}

fn mirroring(screen: &Screen, of: &str) -> MonitorRule {
    let mut fields = lit_rule(screen);
    fields.insert(4, ("mirror", Lua::Text(of.into())));
    MonitorRule {
        output: screen.connector.clone(),
        fields,
        look: Look::Picture(picture_of(screen, Some(of))),
    }
}

fn dark(screen: &Screen) -> MonitorRule {
    MonitorRule {
        output: screen.connector.clone(),
        fields: vec![("disabled", Lua::Flag(true))],
        look: Look::Dark,
    }
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Shown {
    Lit,
    Mirroring,
    Dark,
    LeftToTheLid,
}

fn shown(screen: &Screen, main: Option<&Screen>, purpose: Purpose) -> Shown {
    let lid_shut = purpose == Purpose::Now(Lid::Shut);
    if lid_shut && screen.internal() {
        return Shown::LeftToTheLid;
    }
    match screen.use_as {
        Use::Main | Use::Extend => Shown::Lit,
        Use::Mirror if lid_shut && main.is_some_and(Screen::internal) => Shown::Lit,
        Use::Mirror => Shown::Mirroring,
        Use::Off if purpose == Purpose::AtLogin && screen.internal() => Shown::Lit,
        Use::Off => Shown::Dark,
    }
}

#[must_use]
pub(super) fn rules_for(layout: &Layout, purpose: Purpose) -> Rules {
    let main = layout.main().map(|(_, main)| main);
    let main_connector = main.map(|main| main.connector.as_str()).unwrap_or_default();
    let ordered = layout.ordered();
    let mut lit_rules = Vec::new();
    let mut mirror_rules = Vec::new();
    let mut dark_rules = Vec::new();
    for (_, screen) in &ordered {
        match shown(screen, main, purpose) {
            Shown::Lit if screen.use_as == Use::Main => lit_rules.insert(0, lit(screen)),
            Shown::Lit => lit_rules.push(lit(screen)),
            Shown::Mirroring => mirror_rules.push(mirroring(screen, main_connector)),
            Shown::Dark => dark_rules.push(dark(screen)),
            Shown::LeftToTheLid => {}
        }
    }
    let workspaces = workspace_owners(layout, purpose);
    lit_rules.extend(mirror_rules);
    lit_rules.extend(dark_rules);
    Rules {
        monitors: lit_rules,
        workspaces,
    }
}

fn workspace_owners(layout: &Layout, purpose: Purpose) -> WorkspaceOwners {
    let main = layout.main().map(|(_, main)| main);
    let showing: Vec<&Screen> = layout
        .ordered()
        .into_iter()
        .map(|(_, screen)| screen)
        .filter(|screen| screen.use_as.arranged() && shown(screen, main, purpose) == Shown::Lit)
        .collect();
    let mut owners: Vec<(u8, String)> = showing
        .iter()
        .flat_map(|screen| {
            screen
                .workspaces
                .numbers()
                .into_iter()
                .map(|number| (number, screen.connector.clone()))
        })
        .collect();
    let first_claimed = showing
        .iter()
        .any(|screen| screen.workspaces == Workspaces::FirstFive);
    let main_showing = showing.iter().find(|screen| screen.use_as == Use::Main);
    if let (false, Some(main)) = (first_claimed, main_showing) {
        owners.push((FIRST_WORKSPACE, main.connector.clone()));
    }
    owners.sort();
    owners
}

impl Rules {
    fn workspace_block(&self) -> String {
        let rules: Vec<String> = self
            .workspaces
            .iter()
            .map(|(number, connector)| {
                let default = if *number == FIRST_WORKSPACE {
                    ", default = true"
                } else {
                    ""
                };
                let workspace = quoted(&number.to_string());
                let monitor = quoted(connector);
                format!(
                    "{INDENT}hl.workspace_rule({{ workspace = {workspace}, monitor = {monitor}{default} }}),\n"
                )
            })
            .collect();
        format!(
            "for _, rule in ipairs({WORKSPACE_HANDLES} or {{}}) do pcall(rule.set_enabled, rule, false) end\n{WORKSPACE_HANDLES} = {{\n{}}}",
            rules.concat()
        )
    }

    #[must_use]
    pub(super) fn shows_a_picture(&self) -> bool {
        self.monitors.iter().any(MonitorRule::shows_a_picture)
    }

    #[must_use]
    pub(super) fn mirroring(&self) -> bool {
        self.monitors.iter().any(MonitorRule::mirrors)
    }

    #[must_use]
    pub(super) fn eval_code(
        &self,
        in_effect: &[Output],
        owners_in_effect: &[(u8, String)],
    ) -> Option<String> {
        let mut lines: Vec<String> = self
            .monitors
            .iter()
            .filter(|rule| !rule.already_in_effect(in_effect))
            .map(MonitorRule::inline)
            .collect();
        if lines.is_empty() && self.workspaces == owners_in_effect {
            return None;
        }
        lines.push(self.workspace_block());
        Some(lines.join("\n"))
    }

    #[must_use]
    pub(super) fn file_text(&self, header: &str) -> String {
        let blocks: Vec<String> = self.monitors.iter().map(MonitorRule::block).collect();
        format!(
            "{header}\n\n{}\n\n{}\n",
            blocks.join("\n"),
            self.workspace_block()
        )
    }
}
