use std::collections::HashMap;
use std::collections::HashSet;
use std::io;
use std::path::Path;

use serde::Serialize;
use serde_json::Value;
use tokio::fs;

use super::gesture::Gesture;
use super::key_combo::{Combo, KeyCombo};
use super::shortcuts::store::Mine;
use super::shortcuts::store::Run;
use super::socket;
use super::socket::LuaVerb;
use crate::util::py;

const UNGROUPED: &str = "Other";
const DIRECTIONS: [&str; 4] = ["left", "right", "up", "down"];
const SPELLED_OUT_KEYS_MAX: usize = 4;
const KEY_RANGE: &str = "…";
const DONE: &str = "ok";
const FIELD_SEPARATOR: char = '\t';
const DEFAULTS_SEPARATOR: char = ' ';
const KEPT: &str = "kept";
const POINTER_KEYS: [&str; 2] = ["mouse", "gesture:"];

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "lowercase")]
pub(super) enum State {
    Default,
    Changed,
    Off,
    Added,
    Taken,
}

impl State {
    fn named(text: &str) -> Option<State> {
        match text {
            "default" => Some(State::Default),
            "changed" => Some(State::Changed),
            "off" => Some(State::Off),
            "added" => Some(State::Added),
            "taken" => Some(State::Taken),
            _ => None,
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub(super) struct Shortcut {
    pub(super) id: Option<String>,
    pub(super) group: String,
    pub(super) description: String,
    pub(super) demo: String,
    pub(super) keys: Vec<String>,
    pub(super) defaults: Vec<String>,
    pub(super) state: State,
    pub(super) family: Option<String>,
    pub(super) pointer: bool,
    pub(super) kept: bool,
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub(super) struct Registry {
    pub(super) shortcuts: Vec<Shortcut>,
    pub(super) others: Vec<(String, String)>,
}

#[derive(Serialize, Debug, PartialEq, Eq)]
pub(super) struct Group {
    name: String,
    bindings: Vec<Binding>,
}

#[derive(Serialize, Debug, PartialEq, Eq)]
struct Binding {
    description: String,
    combos: Vec<Vec<String>>,
    demo: String,
    id: Option<String>,
    keys: Vec<String>,
    defaults: Vec<Vec<String>>,
    state: State,
    editable: bool,
    family: Option<String>,
    family_modifiers: Option<String>,
    taken_by: Option<String>,
    added: Option<AddedDetail>,
}

#[derive(Serialize, Debug, PartialEq, Eq)]
struct AddedDetail {
    name: String,
    #[serde(flatten)]
    run: AddedRun,
}

#[derive(Serialize, Debug, PartialEq, Eq)]
#[serde(rename_all = "lowercase")]
enum AddedRun {
    App(String),
    Command(String),
}

struct Row {
    group: String,
    binding: Binding,
}

struct Listed {
    group: String,
    description: String,
    demo: String,
    modifiers: Vec<String>,
    keys: Vec<String>,
    configs: Vec<String>,
}

struct Chord {
    modifiers: Vec<String>,
    keys: Vec<String>,
}

struct Tag<'a> {
    keys: &'a str,
    group: &'a str,
    demo: &'a str,
    description: Option<&'a str>,
    ident: Option<Ident<'a>>,
}

struct Ident<'a> {
    id: &'a str,
    state: State,
    defaults: &'a str,
    family: Option<&'a str>,
    kept: bool,
}

impl<'a> Tag<'a> {
    fn of(line: &'a str) -> Option<Tag<'a>> {
        let mut fields = line.split(FIELD_SEPARATOR);
        let keys = fields.next()?;
        let group = fields.next()?;
        let demo = fields.next().unwrap_or_default();
        let description = fields.next();
        let ident = match fields.next().filter(|id| !id.is_empty()) {
            Some(id) => Some(Ident {
                id,
                state: State::named(fields.next()?)?,
                defaults: fields.next().unwrap_or_default(),
                family: fields.next().filter(|family| !family.is_empty()),
                kept: fields.next() == Some(KEPT),
            }),
            None => None,
        };
        Some(Tag {
            keys,
            group,
            demo,
            description,
            ident,
        })
    }
}

#[derive(Clone, PartialEq, Eq, Hash)]
struct Family {
    group: String,
    stem: String,
    modifiers: Vec<String>,
}

pub(super) async fn registry() -> io::Result<Registry> {
    let path = mars_core_proto::paths::runtime_dir()
        .join(format!("mars-binding-groups-{}.tsv", fastrand::u64(..)));
    let (binds, groups) = tokio::join!(socket::query("binds"), written_groups(&path));
    Ok(registry_of(&binds?, &groups?))
}

async fn written_groups(path: &Path) -> io::Result<String> {
    let code = format!(
        "mars_write_binding_groups({})",
        Value::from(path.to_string_lossy())
    );
    let answer = socket::lua(LuaVerb::Eval, &code).await?;
    if answer != DONE {
        return Err(io::Error::other(answer));
    }
    let groups = fs::read_to_string(path).await?;
    fs::remove_file(path).await?;
    Ok(groups)
}

fn registry_of(binds: &Value, groups: &str) -> Registry {
    let tags: Vec<Tag> = groups.lines().filter_map(Tag::of).collect();
    let mut shortcuts = identified(&tags);
    let owned: HashSet<String> = shortcuts.iter().flat_map(|s| s.keys.clone()).collect();
    let tag_of: HashMap<&str, &Tag> = tags
        .iter()
        .filter(|tag| tag.ident.is_none())
        .map(|tag| (tag.keys, tag))
        .collect();
    let mut others = Vec::new();
    for bind in binds.as_array().into_iter().flatten() {
        let Some(combo) = KeyCombo::of(bind) else {
            continue;
        };
        if owned.contains(&combo.config) {
            continue;
        }
        shortcuts.extend(described(bind, &combo, &tag_of));
        others.push((combo.config, name_of(bind)));
    }
    let gestures = tags.iter().filter(|tag| tag.ident.is_none());
    shortcuts.extend(gestures.filter_map(gesture_shortcut));
    Registry { shortcuts, others }
}

fn identified(tags: &[Tag]) -> Vec<Shortcut> {
    let mut shortcuts: Vec<Shortcut> = Vec::new();
    let mut at_of: HashMap<&str, usize> = HashMap::new();
    for tag in tags {
        let Some(ident) = &tag.ident else {
            continue;
        };
        let at = *at_of.entry(ident.id).or_insert_with(|| {
            shortcuts.push(identified_one(tag, ident));
            shortcuts.len() - 1
        });
        let keys = &mut shortcuts[at].keys;
        if !tag.keys.is_empty() && !keys.iter().any(|key| key == tag.keys) {
            keys.push(tag.keys.to_string());
        }
    }
    shortcuts
}

fn identified_one(tag: &Tag, ident: &Ident) -> Shortcut {
    let defaults: Vec<String> = ident
        .defaults
        .split(DEFAULTS_SEPARATOR)
        .filter(|combo| !combo.is_empty())
        .map(str::to_string)
        .collect();
    let pointer = on_pointer(tag.keys) || defaults.iter().any(|combo| on_pointer(combo));
    Shortcut {
        id: Some(ident.id.to_string()),
        group: tag.group.to_string(),
        description: tag.description.unwrap_or_default().to_string(),
        demo: tag.demo.to_string(),
        keys: Vec::new(),
        defaults,
        state: ident.state,
        family: ident.family.map(str::to_string),
        pointer,
        kept: ident.kept,
    }
}

fn described(bind: &Value, combo: &KeyCombo, tag_of: &HashMap<&str, &Tag>) -> Option<Shortcut> {
    if !bind.get("has_description").is_some_and(py::truthy) {
        return None;
    }
    let description = bind.get("description").and_then(Value::as_str)?;
    let tag = tag_of.get(combo.config.as_str());
    Some(Shortcut {
        id: None,
        group: tag.map_or(UNGROUPED, |t| t.group).to_string(),
        description: description.to_string(),
        demo: tag.map_or("", |t| t.demo).to_string(),
        keys: vec![combo.config.clone()],
        defaults: vec![combo.config.clone()],
        state: State::Default,
        family: None,
        pointer: on_pointer(&combo.config),
        kept: false,
    })
}

fn gesture_shortcut(tag: &Tag) -> Option<Shortcut> {
    Gesture::of(tag.keys)?;
    Some(Shortcut {
        id: None,
        group: tag.group.to_string(),
        description: tag.description?.to_string(),
        demo: tag.demo.to_string(),
        keys: vec![tag.keys.to_string()],
        defaults: vec![tag.keys.to_string()],
        state: State::Default,
        family: None,
        pointer: true,
        kept: false,
    })
}

fn name_of(bind: &Value) -> String {
    let text = |field: &str| bind.get(field).and_then(Value::as_str).unwrap_or_default();
    let described = bind.get("has_description").is_some_and(py::truthy);
    match text("description") {
        description if described && !description.is_empty() => description.to_string(),
        _ => text("dispatcher").to_string(),
    }
}

fn on_pointer(config: &str) -> bool {
    Combo::parsed(config).is_some_and(|combo| {
        POINTER_KEYS
            .iter()
            .any(|pointer| combo.key.starts_with(pointer))
    })
}

#[must_use]
pub(super) fn groups(registry: &Registry, mine: &Mine) -> Vec<Group> {
    let mut rows: Vec<Row> = families(registry)
        .into_iter()
        .map(|members| identified_row(&members, registry, mine))
        .collect();
    let listed: Vec<Listed> = registry
        .shortcuts
        .iter()
        .filter(|shortcut| shortcut.id.is_none())
        .filter_map(listed_of)
        .collect();
    rows.extend(folded(listed).into_iter().map(listed_row));
    gathered(rows)
}

fn families(registry: &Registry) -> Vec<Vec<&Shortcut>> {
    let mut families: Vec<Vec<&Shortcut>> = Vec::new();
    let mut at_of: HashMap<&str, usize> = HashMap::new();
    for shortcut in registry.shortcuts.iter().filter(|s| s.id.is_some()) {
        let Some(family) = shortcut.family.as_deref() else {
            families.push(vec![shortcut]);
            continue;
        };
        let at = *at_of.entry(family).or_insert_with(|| {
            families.push(Vec::new());
            families.len() - 1
        });
        families[at].push(shortcut);
    }
    families
}

fn identified_row(members: &[&Shortcut], registry: &Registry, mine: &Mine) -> Row {
    let first = members[0];
    let family = first.family.as_deref();
    let id = family.map_or_else(|| first.id.clone(), |family| Some(family.to_string()));
    let keys: Vec<String> = members.iter().flat_map(|m| m.keys.clone()).collect();
    let defaults: Vec<String> = members.iter().flat_map(|m| m.defaults.clone()).collect();
    let state = combined(members);
    let kept = members.iter().any(|m| m.kept);
    let pointer = members.iter().any(|m| m.pointer);
    let description = first.description.as_str();
    let description = match family {
        Some(_) => family_stem(description).unwrap_or(description),
        None => description,
    };
    let caps = |combos: &[String]| {
        let chords = chords_of(combos);
        caps_of(if family.is_some() {
            folded_chords(chords)
        } else {
            chords
        })
    };
    let shown_keys = if keys.is_empty() { &defaults } else { &keys };
    Row {
        group: first.group.clone(),
        binding: Binding {
            description: description.to_string(),
            combos: caps(&keys),
            demo: first.demo.clone(),
            defaults: caps(&defaults),
            state,
            editable: !pointer && !kept,
            family: family.and_then(|_| member_range(shown_keys)),
            family_modifiers: family.and_then(|_| keys.first().and_then(|k| modifiers_of(k))),
            taken_by: (state == State::Taken)
                .then(|| taken_by(&defaults, members, registry))
                .flatten(),
            added: (state == State::Added)
                .then(|| id.as_deref().and_then(|id| added_detail(id, mine)))
                .flatten(),
            id,
            keys,
        },
    }
}

fn combined(members: &[&Shortcut]) -> State {
    let first = members[0].state;
    if members.iter().all(|m| m.state == first) {
        return first;
    }
    if members.iter().any(|m| m.state == State::Taken) {
        State::Taken
    } else {
        State::Changed
    }
}

fn taken_by(defaults: &[String], members: &[&Shortcut], registry: &Registry) -> Option<String> {
    let member = |s: &Shortcut| members.iter().any(|m| m.id == s.id);
    let holder = registry
        .shortcuts
        .iter()
        .filter(|s| s.id.is_some() && !member(s))
        .find(|s| s.keys.iter().any(|key| defaults.contains(key)))
        .map(|s| s.description.clone());
    holder.or_else(|| {
        registry
            .others
            .iter()
            .find(|(combo, _)| defaults.contains(combo))
            .map(|(_, name)| name.clone())
    })
}

fn added_detail(id: &str, mine: &Mine) -> Option<AddedDetail> {
    let added = mine.added(id)?;
    let run = match &added.run {
        Run::App(app) => AddedRun::App(app.clone()),
        Run::Command(command) => AddedRun::Command(command.clone()),
    };
    Some(AddedDetail {
        name: added.name.clone(),
        run,
    })
}

fn modifiers_of(config: &str) -> Option<String> {
    Combo::parsed(config).map(|combo| combo.modifiers.to_string())
}

fn member_range(combos: &[String]) -> Option<String> {
    let chords = folded_chords(chords_of(combos));
    chords.first().map(|chord| keys_cap(&chord.keys))
}

fn chords_of(combos: &[String]) -> Vec<Chord> {
    combos.iter().filter_map(|combo| chord_of(combo)).collect()
}

fn chord_of(combo: &str) -> Option<Chord> {
    if let Some(gesture) = Gesture::of(combo) {
        return Some(Chord {
            modifiers: gesture.held,
            keys: vec![gesture.motion],
        });
    }
    let combo = KeyCombo::from_config(combo)?;
    Some(Chord {
        modifiers: combo.modifiers,
        keys: vec![combo.key],
    })
}

fn folded_chords(chords: Vec<Chord>) -> Vec<Chord> {
    let mut folded: Vec<Chord> = Vec::new();
    for chord in chords {
        match folded.iter_mut().find(|f| f.modifiers == chord.modifiers) {
            Some(same) => {
                for key in chord.keys {
                    if !same.keys.contains(&key) {
                        same.keys.push(key);
                    }
                }
            }
            None => folded.push(chord),
        }
    }
    folded
}

fn caps_of(chords: Vec<Chord>) -> Vec<Vec<String>> {
    let mut caps: Vec<Vec<String>> = Vec::new();
    for chord in chords {
        let mut combo = chord.modifiers;
        combo.push(keys_cap(&chord.keys));
        if !caps.contains(&combo) {
            caps.push(combo);
        }
    }
    caps
}

fn listed_of(shortcut: &Shortcut) -> Option<Listed> {
    let config = shortcut.keys.first()?;
    let chord = chord_of(config)?;
    Some(Listed {
        group: shortcut.group.clone(),
        description: shortcut.description.clone(),
        demo: shortcut.demo.clone(),
        modifiers: chord.modifiers,
        keys: chord.keys,
        configs: vec![config.clone()],
    })
}

fn listed_row(one: Listed) -> Row {
    let mut combo = one.modifiers;
    combo.push(keys_cap(&one.keys));
    Row {
        group: one.group,
        binding: Binding {
            description: one.description,
            combos: vec![combo.clone()],
            demo: one.demo,
            id: None,
            keys: one.configs,
            defaults: vec![combo],
            state: State::Default,
            editable: false,
            family: None,
            family_modifiers: None,
            taken_by: None,
            added: None,
        },
    }
}

fn family_stem(description: &str) -> Option<&str> {
    let (stem, last) = description.rsplit_once(' ')?;
    let varies = last.parse::<u32>().is_ok() || DIRECTIONS.contains(&last);
    varies.then_some(stem)
}

fn family_of(listed: &Listed) -> Option<Family> {
    let single_keys = listed.keys.iter().all(|k| k.chars().count() == 1);
    let stem = family_stem(&listed.description).filter(|_| single_keys)?;
    Some(Family {
        group: listed.group.clone(),
        stem: stem.to_string(),
        modifiers: listed.modifiers.clone(),
    })
}

fn folded(listed: Vec<Listed>) -> Vec<Listed> {
    let mut keys_of: HashMap<Family, HashSet<&str>> = HashMap::new();
    for one in &listed {
        if let Some(family) = family_of(one) {
            keys_of
                .entry(family)
                .or_default()
                .extend(one.keys.iter().map(String::as_str));
        }
    }
    let sizes: HashMap<Family, usize> = keys_of
        .into_iter()
        .map(|(f, keys)| (f, keys.len()))
        .collect();
    let mut kept: Vec<Listed> = Vec::new();
    let mut placed: HashMap<Family, usize> = HashMap::new();
    for one in listed {
        let Some(family) = family_of(&one).filter(|f| sizes[f] > 1) else {
            kept.push(one);
            continue;
        };
        if let Some(&at) = placed.get(&family) {
            let into = &mut kept[at];
            for key in one.keys {
                if !into.keys.contains(&key) {
                    into.keys.push(key);
                }
            }
            into.configs.extend(one.configs);
            continue;
        }
        placed.insert(family.clone(), kept.len());
        kept.push(Listed {
            description: family.stem,
            ..one
        });
    }
    kept
}

fn gathered(rows: Vec<Row>) -> Vec<Group> {
    let mut groups: Vec<Group> = Vec::new();
    for Row { group, binding } in rows {
        let at = if let Some(at) = groups.iter().position(|g| g.name == group) {
            at
        } else {
            groups.push(Group {
                name: group,
                bindings: vec![],
            });
            groups.len() - 1
        };
        let bindings = &mut groups[at].bindings;
        let same = bindings.iter_mut().find(|b| {
            b.id.is_none() && binding.id.is_none() && b.description == binding.description
        });
        match same {
            Some(same) => same.absorb(binding),
            None => bindings.push(binding),
        }
    }
    groups
}

impl Binding {
    fn absorb(&mut self, other: Binding) {
        for combo in other.combos {
            if !self.combos.contains(&combo) {
                self.combos.push(combo.clone());
                self.defaults.push(combo);
            }
        }
        for key in other.keys {
            if !self.keys.contains(&key) {
                self.keys.push(key);
            }
        }
    }
}

fn keys_cap(keys: &[String]) -> String {
    match keys {
        [first, .., last] if keys.len() > SPELLED_OUT_KEYS_MAX => {
            format!("{first}{KEY_RANGE}{last}")
        }
        _ => keys.join(" "),
    }
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    use super::*;

    fn bind(modmask: i64, key: &str, keycode: i64, description: &str) -> Value {
        json!({"modmask": modmask, "key": key, "keycode": keycode,
               "has_description": true, "description": description})
    }

    fn rows(groups: &[Group]) -> Vec<(String, String, Vec<Vec<String>>)> {
        groups
            .iter()
            .flat_map(|g| {
                g.bindings
                    .iter()
                    .map(|b| (g.name.clone(), b.description.clone(), b.combos.clone()))
            })
            .collect()
    }

    fn caps(caps: &[&str]) -> Vec<String> {
        caps.iter().map(ToString::to_string).collect()
    }

    fn grouped(binds: &Value, groups: &str) -> Vec<Group> {
        super::groups(&registry_of(binds, groups), &Mine::default())
    }

    fn line(fields: [&str; 7]) -> String {
        let [keys, group, description, id, state, defaults, family] = fields;
        format!("{keys}\t{group}\t\t{description}\t{id}\t{state}\t{defaults}\t{family}\t")
    }

    fn kept(fields: [&str; 7]) -> String {
        format!("{}{KEPT}", line(fields))
    }

    fn row<'g>(groups: &'g [Group], id: &str) -> &'g Binding {
        groups
            .iter()
            .flat_map(|g| &g.bindings)
            .find(|b| b.id.as_deref() == Some(id))
            .expect("a row with that id")
    }

    fn undescribed(modmask: i64, key: &str) -> Value {
        json!({"modmask": modmask, "key": key, "keycode": 0, "has_description": false,
               "description": "", "dispatcher": "HL.Dispatcher(exec_cmd)"})
    }

    #[test]
    fn a_row_of_numbered_keys_folds_into_one() {
        let mut binds = vec![];
        let mut groups = vec![];
        for n in 1..=10 {
            let code = if n == 1 { 19 } else { n + 8 };
            binds.push(bind(64, "", code, &format!("Go to workspace {n}")));
            binds.push(bind(65, "", code, &format!("Move window to workspace {n}")));
            groups.push(format!("SUPER+code:{code}\tWorkspaces"));
            groups.push(format!("SUPER+SHIFT+code:{code}\tWorkspaces"));
        }
        let found = rows(&grouped(&Value::from(binds), &groups.join("\n")));
        assert_eq!(
            found,
            vec![
                (
                    "Workspaces".into(),
                    "Go to workspace".into(),
                    vec![caps(&["Super", "0…9"])]
                ),
                (
                    "Workspaces".into(),
                    "Move window to workspace".into(),
                    vec![caps(&["Super", "Shift", "0…9"])]
                ),
            ]
        );
    }

    #[test]
    fn arrows_are_spelled_out() {
        let binds = json!([
            bind(64, "LEFT", 0, "Move focus left"),
            bind(64, "DOWN", 0, "Move focus down"),
            bind(64, "UP", 0, "Move focus up"),
            bind(64, "RIGHT", 0, "Move focus right"),
        ]);
        let groups =
            "SUPER+left\tWindows\nSUPER+down\tWindows\nSUPER+up\tWindows\nSUPER+right\tWindows";
        let found = rows(&grouped(&binds, groups));
        assert_eq!(
            found,
            vec![(
                "Windows".into(),
                "Move focus".into(),
                vec![caps(&["Super", "← ↓ ↑ →"])]
            )]
        );
    }

    #[test]
    fn named_keys_stay_apart() {
        let binds = json!([
            bind(0, "XF86AudioRaiseVolume", 0, "Volume up"),
            bind(0, "XF86AudioLowerVolume", 0, "Volume down"),
        ]);
        let found = rows(&grouped(&binds, ""));
        assert_eq!(found.len(), 2);
        assert_eq!(found[0].1, "Volume up");
    }

    #[test]
    fn one_description_gathers_its_combos() {
        let binds = json!([
            bind(64, "", 20, "Expand window left"),
            bind(72, "", 20, "Expand window left"),
            bind(64, "", 20, "Expand window left"),
        ]);
        let found = rows(&grouped(&binds, ""));
        assert_eq!(
            found,
            vec![(
                "Other".into(),
                "Expand window left".into(),
                vec![caps(&["Super", "-"]), caps(&["Super", "Alt", "-"])]
            )]
        );
    }

    #[test]
    fn a_folded_row_shows_its_first_binds_demo() {
        let binds = json!([
            bind(64, "LEFT", 0, "Move focus left"),
            bind(64, "RIGHT", 0, "Move focus right"),
            bind(64, "W", 0, "Close window"),
        ]);
        let groups =
            "SUPER+left\tWindows\tfocus\nSUPER+right\tWindows\tfocus-right\nSUPER+w\tWindows";
        let found = grouped(&binds, groups);
        let demos: Vec<&str> = found[0].bindings.iter().map(|b| b.demo.as_str()).collect();
        assert_eq!(demos, vec!["focus", ""]);
        assert_eq!(found[0].bindings[0].description, "Move focus");
    }

    #[test]
    fn a_gesture_line_is_a_row_after_the_keys() {
        let binds = json!([bind(64, "W", 0, "Close window")]);
        let groups = "SUPER+w\tTouchpad\tclose\n\
                      SUPER+gesture:3:up\tTouchpad\tswipe-fullscreen\tFull screen\n\
                      gesture:4:down\tTouchpad\tswipe-screenshot";
        let found = grouped(&binds, groups);
        assert_eq!(
            rows(&found),
            vec![
                (
                    "Touchpad".into(),
                    "Close window".into(),
                    vec![caps(&["Super", "W"])]
                ),
                (
                    "Touchpad".into(),
                    "Full screen".into(),
                    vec![caps(&["Super", "3 fingers", "↑"])]
                ),
            ]
        );
        assert_eq!(found[0].bindings[1].demo, "swipe-fullscreen");
    }

    #[test]
    fn undescribed_and_released_binds_are_left_out() {
        let binds = json!([
            {"modmask": 0, "key": "F24", "has_description": false, "description": ""},
            {"modmask": 0, "key": "F24", "release": true, "has_description": true, "description": "x"},
        ]);
        assert!(grouped(&binds, "").is_empty());
    }

    fn rows_in_file_order() -> Vec<Group> {
        let binds = json!([
            bind(64, "T", 0, "Terminal"),
            bind(64, "X", 0, "Pick colour"),
            bind(64, "RETURN", 0, "Terminal"),
            bind(64, "Q", 0, "Close window"),
        ]);
        let groups = [
            line([
                "SUPER+q",
                "Windows",
                "Close window",
                "window.close",
                "changed",
                "SUPER+w",
                "",
            ]),
            "SUPER+x\tWindows".to_string(),
            line([
                "SUPER+return",
                "Apps",
                "Terminal",
                "app.terminal",
                "default",
                "SUPER+return",
                "",
            ]),
            line([
                "SUPER+t",
                "Apps",
                "Terminal",
                "app.terminal",
                "default",
                "SUPER+t",
                "",
            ]),
        ]
        .join("\n");
        grouped(&binds, &groups)
    }

    #[test]
    fn id_rows_follow_the_groups_file_order() {
        let found = rows_in_file_order();
        assert_eq!(
            rows(&found),
            vec![
                (
                    "Windows".into(),
                    "Close window".into(),
                    vec![caps(&["Super", "Q"])]
                ),
                (
                    "Windows".into(),
                    "Pick colour".into(),
                    vec![caps(&["Super", "X"])]
                ),
                (
                    "Apps".into(),
                    "Terminal".into(),
                    vec![caps(&["Super", "Enter"]), caps(&["Super", "T"])]
                ),
            ]
        );
    }

    #[test]
    fn an_id_row_carries_its_keys_defaults_and_state() {
        let found = rows_in_file_order();
        let close = row(&found, "window.close");
        assert_eq!(close.keys, vec!["SUPER+q"]);
        assert_eq!(close.defaults, vec![caps(&["Super", "W"])]);
        assert_eq!(close.state, State::Changed);
        assert!(close.editable);
        assert_eq!(
            row(&found, "app.terminal").keys,
            vec!["SUPER+return", "SUPER+t"]
        );
    }

    #[test]
    fn an_off_row_has_no_keys_and_shows_its_defaults() {
        let groups = line([
            "",
            "Shell",
            "Night light",
            "shell.night-light",
            "off",
            "SUPER+n",
            "",
        ]);
        let found = grouped(&json!([]), &groups);
        let off = row(&found, "shell.night-light");
        assert!(off.combos.is_empty());
        assert!(off.keys.is_empty());
        assert_eq!(off.defaults, vec![caps(&["Super", "N"])]);
        assert_eq!(off.state, State::Off);
        assert_eq!(off.description, "Night light");
    }

    #[test]
    fn a_taken_row_names_who_holds_its_default() {
        let binds = json!([bind(64, "M", 0, "Spotify"), undescribed(64, "Z")]);
        let groups = [
            line(["", "Apps", "Music", "app.music", "taken", "SUPER+m", ""]),
            line(["", "Apps", "Zoom", "app.zoom", "taken", "SUPER+z", ""]),
            line([
                "SUPER+m",
                "Your shortcuts",
                "Spotify",
                "mine.1",
                "added",
                "",
                "",
            ]),
        ]
        .join("\n");
        let mut mine = Mine::default();
        mine.add(
            "Spotify".into(),
            vec!["SUPER+m".into()],
            Run::App("spotify".into()),
        );
        let found = super::groups(&registry_of(&binds, &groups), &mine);
        assert_eq!(
            row(&found, "app.music").taken_by.as_deref(),
            Some("Spotify")
        );
        assert_eq!(
            row(&found, "app.zoom").taken_by.as_deref(),
            Some("HL.Dispatcher(exec_cmd)")
        );
        let added = row(&found, "mine.1");
        assert_eq!(added.state, State::Added);
        assert!(added.editable);
        assert_eq!(
            serde_json::to_value(&added.added).expect("serializable"),
            json!({"name": "Spotify", "app": "spotify"})
        );
    }

    #[test]
    fn a_family_folds_by_its_id() {
        let mut binds = vec![];
        let mut groups = vec![];
        for code in 10..=19 {
            let digit = (code - 9) % 10;
            binds.push(bind(12, "", code, "Go to workspace"));
            groups.push(line([
                &format!("CTRL+ALT+code:{code}"),
                "Workspaces",
                &format!("Go to workspace {digit}"),
                &format!("workspace.go/{digit}"),
                "changed",
                &format!("SUPER+code:{code}"),
                "workspace.go",
            ]));
        }
        let found = grouped(&Value::from(binds), &groups.join("\n"));
        assert_eq!(found[0].bindings.len(), 1);
        let go = row(&found, "workspace.go");
        assert_eq!(go.description, "Go to workspace");
        assert_eq!(go.combos, vec![caps(&["Ctrl", "Alt", "1…0"])]);
        assert_eq!(go.defaults, vec![caps(&["Super", "1…0"])]);
        assert_eq!(go.family.as_deref(), Some("1…0"));
        assert_eq!(go.family_modifiers.as_deref(), Some("CTRL+ALT"));
        assert_eq!(go.keys.len(), 10);
        assert!(go.editable);
    }

    #[test]
    fn kept_pointer_and_gesture_rows_are_not_editable() {
        let groups = [
            kept([
                "SUPER+SHIFT+r",
                "Shell",
                "Apply updates",
                "shell.apply-updates",
                "default",
                "SUPER+SHIFT+r",
                "",
            ]),
            kept([
                "SUPER+SHIFT+code:201",
                "Shell",
                "Dictate",
                "dictation.hold",
                "default",
                "SUPER+SHIFT+code:201",
                "",
            ]),
            line([
                "SUPER+mouse:272",
                "Windows",
                "Move window",
                "window.drag-move",
                "default",
                "SUPER+mouse:272",
                "",
            ]),
            line([
                "gesture:3:horizontal",
                "Touchpad",
                "Switch workspace",
                "touchpad.switch-workspace",
                "default",
                "gesture:3:horizontal",
                "",
            ]),
        ]
        .join("\n");
        let found = grouped(&json!([]), &groups);
        for id in [
            "shell.apply-updates",
            "dictation.hold",
            "window.drag-move",
            "touchpad.switch-workspace",
        ] {
            assert!(!row(&found, id).editable, "{id}");
        }
        assert_eq!(
            row(&found, "touchpad.switch-workspace").combos,
            vec![caps(&["3 fingers", "← →"])]
        );
        assert_eq!(
            row(&found, "window.drag-move").combos,
            vec![caps(&["Super", "Left drag"])]
        );
    }

    #[test]
    fn only_the_groups_file_marks_a_shortcut_kept() {
        let fields = [
            "SUPER+SHIFT+r",
            "Shell",
            "Apply updates",
            "shell.apply-updates",
            "default",
            "SUPER+SHIFT+r",
            "",
        ];
        let marked = registry_of(&json!([]), &kept(fields));
        assert!(marked.shortcuts[0].kept);
        let unmarked = registry_of(&json!([]), &line(fields));
        assert!(!unmarked.shortcuts[0].kept);
        let found = grouped(&json!([]), &line(fields));
        assert!(row(&found, "shell.apply-updates").editable);
    }

    #[test]
    fn others_are_every_live_bind_without_an_id() {
        let binds = json!([
            bind(64, "Q", 0, "Close window"),
            bind(64, "X", 0, "Pick colour"),
            undescribed(0, "F24"),
        ]);
        let groups = line([
            "SUPER+q",
            "Windows",
            "Close window",
            "window.close",
            "default",
            "SUPER+q",
            "",
        ]);
        let registry = registry_of(&binds, &groups);
        assert_eq!(
            registry.others,
            vec![
                ("SUPER+x".to_string(), "Pick colour".to_string()),
                ("f24".to_string(), "HL.Dispatcher(exec_cmd)".to_string()),
            ]
        );
        let ids: Vec<Option<&str>> = registry.shortcuts.iter().map(|s| s.id.as_deref()).collect();
        assert_eq!(ids, vec![Some("window.close"), None]);
    }

    #[test]
    fn a_line_with_an_unknown_state_is_left_out() {
        let groups = line([
            "SUPER+q",
            "Windows",
            "Close window",
            "window.close",
            "lost",
            "SUPER+q",
            "",
        ]);
        assert!(registry_of(&json!([]), &groups).shortcuts.is_empty());
    }
}
