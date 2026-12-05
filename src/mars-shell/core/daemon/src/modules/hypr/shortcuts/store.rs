use std::collections::BTreeMap;
use std::collections::HashSet;

use thiserror::Error;
use toml_edit::{Array, ArrayOfTables, DocumentMut, Item, Table, TomlError, value};

use super::limits;

const KEYS: &str = "keys";
const MODIFIERS: &str = "modifiers";
const ADDED: &str = "added";
const LAST_ADDED: &str = "last_added";
const ID: &str = "id";
const NAME: &str = "name";
const APP: &str = "app";
const COMMAND: &str = "command";
const RUN: &str = "run";
const ADDED_ID_PREFIX: &str = "mine.";
const FAMILY_MEMBER: char = '/';
const OPEN_APP: &str = "mars-app";
const INDENT: &str = "    ";
const HEADER: &str = "-- Written by mars-core from Settings > Shortcuts \
(~/.config/mars/shortcuts.toml). Edits here are replaced.";

#[derive(Debug, Error)]
pub(crate) enum Unreadable {
    #[error("not TOML: {0}")]
    Toml(#[from] TomlError),
    #[error("{0} isn't what a shortcuts file holds")]
    Shape(String),
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) enum Run {
    App(String),
    Command(String),
}

impl Run {
    #[must_use]
    pub(crate) fn line(&self) -> String {
        match self {
            Run::App(id) => format!("{OPEN_APP} {id}"),
            Run::Command(command) => command.clone(),
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct Added {
    pub(crate) id: String,
    pub(crate) name: String,
    pub(crate) keys: Vec<String>,
    pub(crate) run: Run,
}

impl Added {
    fn within_limits(&self) -> bool {
        limits::is_id(&self.id)
            && limits::is_name(&self.name)
            && limits::is_run(&self.run.line())
            && limits::are_combos(&self.keys)
    }
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub(crate) struct Mine {
    pub(crate) keys: BTreeMap<String, Vec<String>>,
    pub(crate) modifiers: BTreeMap<String, String>,
    pub(crate) added: Vec<Added>,
    pub(crate) last_added: u32,
}

impl Mine {
    pub(crate) fn parsed(text: &str) -> Result<Mine, Unreadable> {
        let document: DocumentMut = text.parse()?;
        let mine = Mine {
            keys: entries(&document, KEYS, combos)?,
            modifiers: entries(&document, MODIFIERS, |item| {
                item.as_str().map(str::to_string)
            })?,
            added: added_of(&document)?,
            last_added: last_added_of(&document)?,
        };
        match mine.outside_limits() {
            Some(field) => Err(Unreadable::Shape(field)),
            None => Ok(mine),
        }
    }

    #[must_use]
    pub(crate) fn outside_limits(&self) -> Option<String> {
        let keys = self
            .keys
            .iter()
            .find(|(id, combos)| !limits::is_id(id) || !limits::are_combos(combos));
        if let Some((id, _)) = keys {
            return Some(format!("{KEYS}.{id}"));
        }
        let modifiers = self
            .modifiers
            .iter()
            .find(|(id, held)| !limits::is_id(id) || !limits::is_modifiers(held));
        if let Some((id, _)) = modifiers {
            return Some(format!("{MODIFIERS}.{id}"));
        }
        if self.added.len() > limits::MOST_ADDED {
            return Some(ADDED.to_string());
        }
        let mut seen = HashSet::new();
        self.added
            .iter()
            .find(|one| !seen.insert(one.id.as_str()) || !one.within_limits())
            .map(|one| format!("{ADDED}.{}", one.id))
    }

    #[must_use]
    pub(crate) fn toml(&self) -> String {
        let mut keys = Table::new();
        for (id, combos) in &self.keys {
            keys.insert(id, value(array_of(combos)));
        }
        let mut modifiers = Table::new();
        for (id, held) in &self.modifiers {
            modifiers.insert(id, value(held.as_str()));
        }
        let mut document = DocumentMut::new();
        if self.last_added > 0 {
            document.insert(LAST_ADDED, value(i64::from(self.last_added)));
        }
        document.insert(KEYS, Item::Table(keys));
        document.insert(MODIFIERS, Item::Table(modifiers));
        if !self.added.is_empty() {
            let mut added = ArrayOfTables::new();
            for one in &self.added {
                added.push(added_table(one));
            }
            document.insert(ADDED, Item::ArrayOfTables(added));
        }
        document.to_string()
    }

    #[must_use]
    pub(crate) fn lua(&self) -> String {
        let keys = self
            .keys
            .iter()
            .map(|(id, combos)| format!("[{}] = {}", lua_string(id), lua_list(combos)));
        let modifiers = self
            .modifiers
            .iter()
            .map(|(id, held)| format!("[{}] = {}", lua_string(id), lua_string(held)));
        let added = self.added.iter().map(added_lua);
        format!(
            "{HEADER}\nreturn {{\n{}{}{}}}\n",
            section(KEYS, keys),
            section(MODIFIERS, modifiers),
            section(ADDED, added)
        )
    }

    pub(crate) fn set_keys(&mut self, id: &str, keys: Vec<String>) {
        self.keys.insert(id.to_string(), keys);
    }

    pub(crate) fn set_modifiers(&mut self, family: &str, modifiers: String) {
        self.drop_members(family);
        self.modifiers.insert(family.to_string(), modifiers);
    }

    pub(crate) fn reset(&mut self, id: &str) {
        self.keys.remove(id);
        self.modifiers.remove(id);
        self.drop_members(id);
    }

    pub(crate) fn reset_all(&mut self) {
        self.keys.clear();
        self.modifiers.clear();
    }

    pub(crate) fn add(&mut self, name: String, keys: Vec<String>, run: Run) -> Option<String> {
        let id = self.next_added_id()?;
        self.added.push(Added {
            id: id.clone(),
            name,
            keys,
            run,
        });
        Some(id)
    }

    pub(crate) fn replace_added(
        &mut self,
        id: &str,
        name: String,
        keys: Vec<String>,
        run: Run,
    ) -> bool {
        let Some(one) = self.added.iter_mut().find(|one| one.id == id) else {
            return false;
        };
        one.name = name;
        one.keys = keys;
        one.run = run;
        true
    }

    pub(crate) fn remove_added(&mut self, id: &str) -> bool {
        let before = self.added.len();
        self.added.retain(|one| one.id != id);
        self.added.len() != before
    }

    #[must_use]
    pub(crate) fn added(&self, id: &str) -> Option<&Added> {
        self.added.iter().find(|one| one.id == id)
    }

    fn drop_members(&mut self, family: &str) {
        let prefix = format!("{family}{FAMILY_MEMBER}");
        self.keys.retain(|id, _| !id.starts_with(&prefix));
    }

    fn next_added_id(&mut self) -> Option<String> {
        let highest = self
            .added
            .iter()
            .filter_map(|one| one.id.strip_prefix(ADDED_ID_PREFIX)?.parse::<u32>().ok())
            .max()
            .unwrap_or(0);
        self.last_added = self.last_added.max(highest).checked_add(1)?;
        Some(format!("{ADDED_ID_PREFIX}{}", self.last_added))
    }
}

#[must_use]
pub(crate) fn is_app_id(id: &str) -> bool {
    let allowed = |c: char| c.is_ascii_alphanumeric() || matches!(c, '.' | '_' | '-');
    !id.is_empty() && !id.starts_with('-') && id.chars().all(allowed)
}

#[must_use]
fn decimal_escape(control: char) -> String {
    format!("{:03}", u32::from(control))
}

pub(crate) fn lua_string(text: &str) -> String {
    let mut out = String::with_capacity(text.len() + 2);
    out.push('"');
    for c in text.chars() {
        match c {
            '\\' => out.push_str("\\\\"),
            '"' => out.push_str("\\\""),
            '\n' => out.push_str("\\n"),
            '\r' => out.push_str("\\r"),
            c if c.is_ascii_control() => {
                out.push('\\');
                out.push_str(&decimal_escape(c));
            }
            c => out.push(c),
        }
    }
    out.push('"');
    out
}

fn entries<T>(
    document: &DocumentMut,
    name: &str,
    read: impl Fn(&Item) -> Option<T>,
) -> Result<BTreeMap<String, T>, Unreadable> {
    let Some(item) = document.get(name) else {
        return Ok(BTreeMap::new());
    };
    let table = item
        .as_table_like()
        .ok_or_else(|| Unreadable::Shape(name.to_string()))?;
    table
        .iter()
        .map(|(id, item)| {
            read(item)
                .map(|found| (id.to_string(), found))
                .ok_or_else(|| Unreadable::Shape(format!("{name}.{id}")))
        })
        .collect()
}

fn combos(item: &Item) -> Option<Vec<String>> {
    item.as_array()?
        .iter()
        .map(|combo| combo.as_str().map(str::to_string))
        .collect()
}

fn last_added_of(document: &DocumentMut) -> Result<u32, Unreadable> {
    let Some(item) = document.get(LAST_ADDED) else {
        return Ok(0);
    };
    item.as_integer()
        .and_then(|last| u32::try_from(last).ok())
        .ok_or_else(|| Unreadable::Shape(LAST_ADDED.to_string()))
}

fn added_of(document: &DocumentMut) -> Result<Vec<Added>, Unreadable> {
    let Some(item) = document.get(ADDED) else {
        return Ok(vec![]);
    };
    let shape = || Unreadable::Shape(ADDED.to_string());
    let tables = item.as_array_of_tables().ok_or_else(shape)?;
    tables
        .iter()
        .map(|table| added_from(table).ok_or_else(shape))
        .collect()
}

fn added_from(table: &Table) -> Option<Added> {
    let text = |field: &str| table.get(field).and_then(Item::as_str).map(str::to_string);
    let run = match (text(APP), text(COMMAND)) {
        (Some(app), None) if is_app_id(&app) => Run::App(app),
        (None, Some(command)) => Run::Command(command),
        _ => return None,
    };
    Some(Added {
        id: text(ID)?,
        name: text(NAME)?,
        keys: combos(table.get(KEYS)?)?,
        run,
    })
}

fn array_of(combos: &[String]) -> Array {
    let mut array: Array = combos.iter().map(String::as_str).collect();
    array.fmt();
    array
}

fn added_table(one: &Added) -> Table {
    let (field, text) = match &one.run {
        Run::App(app) => (APP, app),
        Run::Command(command) => (COMMAND, command),
    };
    let mut table = Table::new();
    table.insert(ID, value(one.id.as_str()));
    table.insert(NAME, value(one.name.as_str()));
    table.insert(KEYS, value(array_of(&one.keys)));
    table.insert(field, value(text.as_str()));
    table
}

fn section(name: &str, entries: impl Iterator<Item = String>) -> String {
    let lines = entries.fold(String::new(), |mut lines, entry| {
        lines.push_str(INDENT);
        lines.push_str(INDENT);
        lines.push_str(&entry);
        lines.push_str(",\n");
        lines
    });
    if lines.is_empty() {
        return format!("{INDENT}{name} = {{}},\n");
    }
    format!("{INDENT}{name} = {{\n{lines}{INDENT}}},\n")
}

fn lua_list(items: &[String]) -> String {
    if items.is_empty() {
        return "{}".to_string();
    }
    let quoted: Vec<String> = items.iter().map(|item| lua_string(item)).collect();
    format!("{{ {} }}", quoted.join(", "))
}

fn added_lua(one: &Added) -> String {
    format!(
        "{{ {ID} = {}, {NAME} = {}, {KEYS} = {}, {RUN} = {} }}",
        lua_string(&one.id),
        lua_string(&one.name),
        lua_list(&one.keys),
        lua_string(&one.run.line())
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    const SAMPLE: &str = r#"
[keys]
"window.close" = ["SUPER+q"]
"app.terminal" = ["SUPER+return", "SUPER+t", "CTRL+ALT+t"]
"shell.night-light" = []

[modifiers]
"workspace.go" = "CTRL+ALT"

[[added]]
id = "mine.1"
name = "Spotify"
keys = ["SUPER+m"]
app = "spotify"
"#;

    fn list(items: &[&str]) -> Vec<String> {
        items.iter().map(ToString::to_string).collect()
    }

    fn sample() -> Mine {
        Mine::parsed(SAMPLE).expect("the sample parses")
    }

    #[test]
    fn the_sample_reads_into_its_parts() {
        let mine = sample();
        assert_eq!(mine.keys["window.close"], list(&["SUPER+q"]));
        assert!(mine.keys["shell.night-light"].is_empty());
        assert_eq!(mine.modifiers["workspace.go"], "CTRL+ALT");
        assert_eq!(
            mine.added,
            vec![Added {
                id: "mine.1".into(),
                name: "Spotify".into(),
                keys: list(&["SUPER+m"]),
                run: Run::App("spotify".into()),
            }]
        );
    }

    #[test]
    fn written_toml_reads_back_the_same() {
        let mut mine = sample();
        mine.add(
            "Top".into(),
            list(&["SUPER+ALT+b"]),
            Run::Command("btop \"x\" \\ y".into()),
        );
        let again = Mine::parsed(&mine.toml()).expect("written TOML parses");
        assert_eq!(again, mine);
        assert_eq!(again.toml(), mine.toml());
    }

    #[test]
    fn an_empty_file_is_no_changes() {
        assert_eq!(Mine::parsed("").expect("empty parses"), Mine::default());
    }

    #[test]
    fn a_wrong_shape_is_unreadable() {
        for text in [
            "keys = 3",
            "[keys]\n\"window.close\" = \"SUPER+q\"",
            "[modifiers]\n\"workspace.go\" = [\"SUPER\"]",
            "[[added]]\nid = \"mine.1\"\nname = \"A\"\nkeys = []",
            "[[added]]\nid = \"mine.1\"\nname = \"A\"\nkeys = []\napp = \"a b\"",
            "[[added]]\nid = \"mine.1\"\nname = \"A\"\nkeys = []\napp = \"a\"\ncommand = \"b\"",
        ] {
            assert!(
                matches!(Mine::parsed(text), Err(Unreadable::Shape(_))),
                "{text}"
            );
        }
        assert!(matches!(Mine::parsed("[keys"), Err(Unreadable::Toml(_))));
    }

    #[test]
    fn the_sample_renders_as_data_only_lua() {
        let expected = format!(
            "{HEADER}
return {{
    keys = {{
        [\"app.terminal\"] = {{ \"SUPER+return\", \"SUPER+t\", \"CTRL+ALT+t\" }},
        [\"shell.night-light\"] = {{}},
        [\"window.close\"] = {{ \"SUPER+q\" }},
    }},
    modifiers = {{
        [\"workspace.go\"] = \"CTRL+ALT\",
    }},
    added = {{
        {{ id = \"mine.1\", name = \"Spotify\", keys = {{ \"SUPER+m\" }}, run = \"mars-app spotify\" }},
    }},
}}
"
        );
        assert_eq!(sample().lua(), expected);
    }

    #[test]
    fn nothing_set_renders_empty_tables() {
        assert_eq!(
            Mine::default().lua(),
            format!(
                "{HEADER}\nreturn {{\n    keys = {{}},\n    modifiers = {{}},\n    added = {{}},\n}}\n"
            )
        );
    }

    #[test]
    fn a_command_renders_as_it_is() {
        let mut mine = Mine::default();
        mine.add("Top".into(), vec![], Run::Command("kitty -e btop".into()));
        assert!(mine.lua().contains("run = \"kitty -e btop\""));
    }

    #[test]
    fn lua_strings_escape_what_would_end_or_bend_them() {
        assert_eq!(lua_string("a\"b"), r#""a\"b""#);
        assert_eq!(lua_string("a\\b"), r#""a\\b""#);
        assert_eq!(lua_string("a\nb\rc"), r#""a\nb\rc""#);
        assert_eq!(lua_string("]]"), r#""]]""#);
        assert_eq!(lua_string("a\u{1}1\u{7f}"), r#""a\0011\127""#);
        assert_eq!(lua_string("Café ✓"), "\"Café ✓\"");
    }

    #[test]
    fn reset_all_keeps_added_shortcuts() {
        let mut mine = sample();
        mine.reset_all();
        assert!(mine.keys.is_empty());
        assert!(mine.modifiers.is_empty());
        assert_eq!(mine.added.len(), 1);
    }

    #[test]
    fn reset_one_drops_its_keys_and_its_family_members() {
        let mut mine = sample();
        mine.set_keys("workspace.go/1", list(&["SUPER+a"]));
        mine.reset("workspace.go");
        mine.reset("window.close");
        assert!(!mine.modifiers.contains_key("workspace.go"));
        assert!(!mine.keys.contains_key("workspace.go/1"));
        assert!(!mine.keys.contains_key("window.close"));
        assert!(mine.keys.contains_key("app.terminal"));
    }

    #[test]
    fn a_family_change_leaves_no_member_overrides() {
        let mut mine = Mine::default();
        mine.set_keys("workspace.go/1", list(&["SUPER+a"]));
        mine.set_modifiers("workspace.go", "SUPER+ALT".into());
        assert!(mine.keys.is_empty());
        assert_eq!(mine.modifiers["workspace.go"], "SUPER+ALT");
    }

    #[test]
    fn added_shortcuts_take_the_next_free_id() {
        let mut mine = sample();
        let id = mine.add("B".into(), vec![], Run::App("b".into()));
        assert_eq!(id.as_deref(), Some("mine.2"));
        assert!(mine.remove_added("mine.1"));
        let next = mine.add("C".into(), vec![], Run::App("c".into()));
        assert_eq!(next.as_deref(), Some("mine.3"));
        assert!(!mine.remove_added("mine.1"));
    }

    #[test]
    fn the_newest_added_id_is_never_given_again() {
        let mut mine = sample();
        let newest = mine
            .add("B".into(), vec![], Run::App("b".into()))
            .expect("an id is free");
        assert!(mine.remove_added(&newest));
        let mut again = Mine::parsed(&mine.toml()).expect("written TOML parses");
        let next = again.add("C".into(), vec![], Run::App("c".into()));
        assert_eq!(next.as_deref(), Some("mine.3"));
    }

    #[test]
    fn no_id_is_given_past_the_last_number() {
        let mut mine = Mine {
            last_added: u32::MAX,
            ..Mine::default()
        };
        assert_eq!(mine.add("B".into(), vec![], Run::App("b".into())), None);
        assert!(mine.added.is_empty());
        assert_eq!(mine.last_added, u32::MAX);
        let mut held = Mine::default();
        held.added.push(Added {
            id: format!("{ADDED_ID_PREFIX}{}", u32::MAX),
            name: "A".into(),
            keys: vec![],
            run: Run::App("a".into()),
        });
        assert_eq!(held.add("B".into(), vec![], Run::App("b".into())), None);
        assert_eq!(held.added.len(), 1);
    }

    #[test]
    fn a_file_past_the_lua_readers_limits_is_unreadable() {
        let added = |fields: &str| format!("[[added]]\nid = \"mine.1\"\nkeys = []\n{fields}");
        let long_app = format!("app = \"{}\"", "a".repeat(limits::LONGEST_RUN_BYTES));
        let many_keys = ["\"SUPER+q\""; limits::MOST_KEYS + 1].join(", ");
        for text in [
            "[keys]\n\"window close\" = []".to_string(),
            "[keys]\n\"window.close\" = [\"SUPER+ä\"]".to_string(),
            "[keys]\n\"window.close\" = [\"SUPER+q+w\"]".to_string(),
            format!("[keys]\n\"window.close\" = [{many_keys}]"),
            "[modifiers]\n\"workspace.go\" = \"\"".to_string(),
            "[modifiers]\n\"workspace.go\" = \"SUPER+q\"".to_string(),
            added(&format!("name = \"A\"\n{long_app}")),
            added("name = \"\"\napp = \"a\""),
            added("name = \"A\"\ncommand = \"\""),
            format!(
                "{}\n{}",
                added("name = \"A\"\napp = \"a\""),
                added("name = \"B\"\napp = \"b\"")
            ),
            "last_added = -1".to_string(),
        ] {
            assert!(
                matches!(Mine::parsed(&text), Err(Unreadable::Shape(_))),
                "{text}"
            );
        }
    }

    #[test]
    fn replacing_an_added_shortcut_keeps_its_id() {
        let mut mine = sample();
        assert!(mine.replace_added(
            "mine.1",
            "Music".into(),
            list(&["SUPER+ALT+m"]),
            Run::Command("spotify".into())
        ));
        let one = mine.added("mine.1").expect("still there");
        assert_eq!(one.name, "Music");
        assert_eq!(one.run, Run::Command("spotify".into()));
        assert!(!mine.replace_added("mine.9", "X".into(), vec![], Run::App("x".into())));
    }

    #[test]
    fn app_ids_are_plain_names() {
        for good in ["spotify", "org.gnome.Nautilus", "zen_browser-2"] {
            assert!(is_app_id(good), "{good}");
        }
        for bad in ["", "a b", "a;rm", "$(x)", "-e", "a/b"] {
            assert!(!is_app_id(bad), "{bad}");
        }
    }
}
