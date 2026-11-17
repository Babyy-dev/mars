use std::collections::HashMap;
use std::collections::HashSet;
use std::io;
use std::path::Path;

use serde::Serialize;
use serde_json::Value;
use tokio::fs;

use super::gesture::Gesture;
use super::key_combo::KeyCombo;
use super::socket;
use super::socket::LuaVerb;
use crate::util::py;

const UNGROUPED: &str = "Other";
const DIRECTIONS: [&str; 4] = ["left", "right", "up", "down"];
const SPELLED_OUT_KEYS_MAX: usize = 4;
const KEY_RANGE: &str = "…";
const DONE: &str = "ok";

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
}

struct Listed {
    group: String,
    description: String,
    demo: String,
    modifiers: Vec<String>,
    keys: Vec<String>,
}

struct Tag<'a> {
    keys: &'a str,
    group: &'a str,
    demo: &'a str,
    description: Option<&'a str>,
}

impl<'a> Tag<'a> {
    fn of(line: &'a str) -> Option<Tag<'a>> {
        let mut fields = line.split('\t');
        Some(Tag {
            keys: fields.next()?,
            group: fields.next()?,
            demo: fields.next().unwrap_or_default(),
            description: fields.next(),
        })
    }
}

#[derive(Clone, PartialEq, Eq, Hash)]
struct Family {
    group: String,
    stem: String,
    modifiers: Vec<String>,
}

pub(super) async fn read() -> io::Result<Vec<Group>> {
    let path = mars_core_proto::paths::runtime_dir()
        .join(format!("mars-binding-groups-{}.tsv", fastrand::u64(..)));
    let (binds, groups) = tokio::join!(socket::query("binds"), written_groups(&path));
    Ok(grouped(&binds?, &groups?))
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

fn grouped(binds: &Value, groups: &str) -> Vec<Group> {
    let tags: Vec<Tag> = groups.lines().filter_map(Tag::of).collect();
    let tag_of: HashMap<&str, &Tag> = tags.iter().map(|tag| (tag.keys, tag)).collect();
    let mut listed: Vec<Listed> = binds
        .as_array()
        .into_iter()
        .flatten()
        .filter_map(|bind| listed(bind, &tag_of))
        .collect();
    listed.extend(tags.iter().filter_map(gesture_listed));
    gathered(folded(listed))
}

fn listed(bind: &Value, tag_of: &HashMap<&str, &Tag>) -> Option<Listed> {
    if !bind.get("has_description").is_some_and(py::truthy) {
        return None;
    }
    let description = bind.get("description").and_then(Value::as_str)?;
    let combo = KeyCombo::of(bind)?;
    let tag = tag_of.get(combo.config.as_str());
    Some(Listed {
        group: tag.map_or(UNGROUPED, |t| t.group).to_string(),
        description: description.to_string(),
        demo: tag.map_or("", |t| t.demo).to_string(),
        modifiers: combo.modifiers,
        keys: vec![combo.key],
    })
}

fn gesture_listed(tag: &Tag) -> Option<Listed> {
    let gesture = Gesture::of(tag.keys)?;
    Some(Listed {
        group: tag.group.to_string(),
        description: tag.description?.to_string(),
        demo: tag.demo.to_string(),
        modifiers: gesture.held,
        keys: vec![gesture.motion],
    })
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
            let keys = &mut kept[at].keys;
            for key in one.keys {
                if !keys.contains(&key) {
                    keys.push(key);
                }
            }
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

fn gathered(listed: Vec<Listed>) -> Vec<Group> {
    let mut groups: Vec<Group> = Vec::new();
    for one in listed {
        let mut combo = one.modifiers;
        combo.push(keys_cap(&one.keys));
        let at = if let Some(at) = groups.iter().position(|g| g.name == one.group) {
            at
        } else {
            groups.push(Group {
                name: one.group,
                bindings: vec![],
            });
            groups.len() - 1
        };
        let bindings = &mut groups[at].bindings;
        match bindings
            .iter_mut()
            .find(|b| b.description == one.description)
        {
            Some(binding) if binding.combos.contains(&combo) => {}
            Some(binding) => binding.combos.push(combo),
            None => bindings.push(Binding {
                description: one.description,
                combos: vec![combo],
                demo: one.demo,
            }),
        }
    }
    groups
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
}
