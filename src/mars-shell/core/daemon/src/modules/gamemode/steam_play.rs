use std::fs;
use std::ops::Range;
use std::path::Path;

use super::key_values;
use super::key_values::Block;
use super::key_values::Edit;
use super::key_values::Value;
use super::key_values::tabs;

const STEAM_PATH: [&str; 4] = ["InstallConfigStore", "Software", "Valve", "Steam"];
const MAPPING: &str = "CompatToolMapping";
const EVERY_OTHER_GAME: &str = "0";
const TOOL_NAME: &str = "name";
const DEFAULT_PRIORITY: &str = "75";
const HAND_INSTALLED_GE: &str = "GE-Proton";
const GE_TOOL_FILE: &str =
    "usr/share/steam/compatibilitytools.d/proton-ge-custom/compatibilitytool.vdf";
const GE_TOOL_PATH: [&str; 2] = ["compatibilitytools", "compat_tools"];

#[must_use]
pub(super) fn ge_proton(sysroot: &Path) -> Option<String> {
    let text = fs::read_to_string(sysroot.join(GE_TOOL_FILE)).ok()?;
    let tools = key_values::parse(&text)?.into_path(&text, &GE_TOOL_PATH)?;
    tools
        .pairs
        .iter()
        .find(|pair| matches!(pair.value, Value::Block(_)))
        .map(|pair| text[pair.key.clone()].to_string())
}

pub(super) struct SteamPlay {
    text: String,
    steam: Option<Block>,
}

struct Choice {
    whole: Range<usize>,
    tool: Range<usize>,
    every_other_game: bool,
}

fn tool_block(depth: usize, key: &str, tool: &str) -> String {
    let outer = tabs(depth);
    let inner = tabs(depth + 1);
    format!(
        "{outer}\"{key}\"\n{outer}{{\n{inner}\"{TOOL_NAME}\"\t\t\"{tool}\"\n{inner}\"config\"\t\t\"\"\n{inner}\"priority\"\t\t\"{DEFAULT_PRIORITY}\"\n{outer}}}\n"
    )
}

impl SteamPlay {
    #[must_use]
    pub(super) fn parse(text: String) -> Option<SteamPlay> {
        let steam = key_values::parse(&text)?.into_path(&text, &STEAM_PATH);
        Some(SteamPlay { text, steam })
    }

    #[must_use]
    pub(super) fn text(&self) -> &str {
        &self.text
    }

    fn mapping(&self) -> Option<&Block> {
        self.steam
            .as_ref()?
            .blocks_named(&self.text, MAPPING)
            .next()
    }

    fn choices(&self) -> Vec<Choice> {
        let Some(mapping) = self.mapping() else {
            return Vec::new();
        };
        mapping
            .pairs
            .iter()
            .filter_map(|pair| {
                let Value::Block(game) = &pair.value else {
                    return None;
                };
                let tool = game.texts_named(&self.text, TOOL_NAME).next()?;
                let after_close = game.close + 1;
                let end = if self.text[after_close..].starts_with('\n') {
                    after_close + 1
                } else {
                    after_close
                };
                Some(Choice {
                    whole: key_values::line_start(&self.text, pair.key.start)..end,
                    tool,
                    every_other_game: pair.is_named(&self.text, EVERY_OTHER_GAME),
                })
            })
            .collect()
    }

    #[must_use]
    pub(super) fn default_tool(&self) -> Option<&str> {
        self.choices()
            .into_iter()
            .find(|choice| choice.every_other_game)
            .map(|choice| &self.text[choice.tool])
    }

    #[must_use]
    pub(super) fn with_default(&self, tool: &str, on: bool) -> String {
        let edits = if on {
            self.made_default(tool)
        } else {
            self.unmade_default(tool)
        };
        key_values::edited(&self.text, edits)
    }

    fn made_default(&self, tool: &str) -> Vec<Edit> {
        let Some(steam) = &self.steam else {
            return Vec::new();
        };
        let Some(mapping) = self.mapping() else {
            let at = steam.line_start_of_close(&self.text);
            let depth = steam.depth;
            let with = format!(
                "{outer}\"{MAPPING}\"\n{outer}{{\n{entry}{outer}}}\n",
                outer = tabs(depth),
                entry = tool_block(depth + 1, EVERY_OTHER_GAME, tool),
            );
            return vec![Edit {
                replaced: at..at,
                with,
            }];
        };
        let choices = self.choices();
        let mut edits: Vec<Edit> = choices
            .iter()
            .filter(|choice| {
                let chosen = &self.text[choice.tool.clone()];
                chosen != tool && (choice.every_other_game || chosen.starts_with(HAND_INSTALLED_GE))
            })
            .map(|choice| Edit {
                replaced: choice.tool.clone(),
                with: tool.to_string(),
            })
            .collect();
        if !choices.iter().any(|choice| choice.every_other_game) {
            let at = mapping.line_start_of_close(&self.text);
            edits.push(Edit {
                replaced: at..at,
                with: tool_block(mapping.depth, EVERY_OTHER_GAME, tool),
            });
        }
        edits
    }

    fn unmade_default(&self, tool: &str) -> Vec<Edit> {
        self.choices()
            .into_iter()
            .filter(|choice| choice.every_other_game && self.text[choice.tool.clone()] == *tool)
            .map(|choice| Edit {
                replaced: choice.whole,
                with: String::new(),
            })
            .collect()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const GE: &str = "Proton-GE";
    const CONFIG: &str = "\"InstallConfigStore\"\n{\n\t\"Software\"\n\t{\n\t\t\"Valve\"\n\t\t{\n\t\t\t\"Steam\"\n\t\t\t{\n\t\t\t\t\"CompatToolMapping\"\n\t\t\t\t{\n\t\t\t\t\t\"728880\"\n\t\t\t\t\t{\n\t\t\t\t\t\t\"name\"\t\t\"proton_hotfix\"\n\t\t\t\t\t\t\"config\"\t\t\"\"\n\t\t\t\t\t\t\"priority\"\t\t\"250\"\n\t\t\t\t\t}\n\t\t\t\t\t\"381210\"\n\t\t\t\t\t{\n\t\t\t\t\t\t\"name\"\t\t\"GE-Proton10-29\"\n\t\t\t\t\t\t\"config\"\t\t\"\"\n\t\t\t\t\t\t\"priority\"\t\t\"250\"\n\t\t\t\t\t}\n\t\t\t\t}\n\t\t\t\t\"AutoUpdateWindowEnabled\"\t\t\"0\"\n\t\t\t}\n\t\t}\n\t}\n}\n";

    fn config(text: &str) -> SteamPlay {
        SteamPlay::parse(text.to_string()).unwrap()
    }

    #[test]
    fn making_it_the_default_adds_the_every_other_game_entry_and_moves_hand_installed_ge() {
        let on = config(CONFIG).with_default(GE, true);
        let expected = CONFIG
            .replace("\"GE-Proton10-29\"", "\"Proton-GE\"")
            .replace(
                "\t\t\t\t\t}\n\t\t\t\t}\n\t\t\t\t\"AutoUpdate",
                "\t\t\t\t\t}\n\t\t\t\t\t\"0\"\n\t\t\t\t\t{\n\t\t\t\t\t\t\"name\"\t\t\"Proton-GE\"\n\t\t\t\t\t\t\"config\"\t\t\"\"\n\t\t\t\t\t\t\"priority\"\t\t\"75\"\n\t\t\t\t\t}\n\t\t\t\t}\n\t\t\t\t\"AutoUpdate",
            );
        assert_eq!(on, expected);
        assert_eq!(config(&on).default_tool(), Some(GE));
        assert_eq!(config(&on).with_default(GE, true), on);
    }

    #[test]
    fn an_other_default_is_replaced_and_other_games_choices_are_kept() {
        let with_default = config(CONFIG).with_default("proton_experimental", true);
        let on = config(&with_default).with_default(GE, true);
        assert_eq!(config(&on).default_tool(), Some(GE));
        assert!(on.contains("\"proton_hotfix\""));
    }

    #[test]
    fn taking_it_away_removes_only_its_own_default() {
        let on = config(CONFIG).with_default(GE, true);
        let off = config(&on).with_default(GE, false);
        assert_eq!(off, CONFIG.replace("\"GE-Proton10-29\"", "\"Proton-GE\""));
        assert_eq!(config(&off).default_tool(), None);

        let other = config(CONFIG).with_default("proton_experimental", true);
        assert_eq!(config(&other).with_default(GE, false), other);
    }

    #[test]
    fn a_steam_block_without_a_mapping_gets_one() {
        let text = "\"InstallConfigStore\"\n{\n\t\"Software\"\n\t{\n\t\t\"Valve\"\n\t\t{\n\t\t\t\"Steam\"\n\t\t\t{\n\t\t\t}\n\t\t}\n\t}\n}\n";
        let on = config(text).with_default(GE, true);
        assert_eq!(config(&on).default_tool(), Some(GE));
        assert!(on.contains("\n\t\t\t\t\"CompatToolMapping\"\n\t\t\t\t{\n\t\t\t\t\t\"0\"\n"));
    }

    #[test]
    fn the_ge_tool_is_named_by_its_own_file() {
        let root =
            std::env::temp_dir().join(format!("mars-core-steam-play-{}", std::process::id()));
        if root.exists() {
            fs::remove_dir_all(&root).unwrap();
        }
        assert_eq!(ge_proton(&root), None);
        let file = root.join(GE_TOOL_FILE);
        fs::create_dir_all(file.parent().unwrap()).unwrap();
        fs::write(
            &file,
            "\"compatibilitytools\"\n{\n  \"compat_tools\"\n  {\n    \"Proton-GE\" // Internal name of this tool\n    {\n      \"install_path\" \".\"\n      \"display_name\" \"Proton-GE\"\n    }\n  }\n}\n",
        )
        .unwrap();
        assert_eq!(ge_proton(&root).as_deref(), Some(GE));
        fs::remove_dir_all(&root).unwrap();
    }
}
