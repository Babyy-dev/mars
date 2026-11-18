use std::ops::Range;
use std::vec::IntoIter;

use super::launch_options::Wrapper;

const APPS_PATH: [&str; 5] = ["UserLocalConfigStore", "Software", "Valve", "Steam", "apps"];
const LAUNCH_OPTIONS: &str = "LaunchOptions";

enum Token {
    Text(Range<usize>),
    Open,
    Close(usize),
}

enum Value {
    Text(Range<usize>),
    Block(Block),
}

struct Pair {
    key: Range<usize>,
    value: Value,
}

struct Block {
    pairs: Vec<Pair>,
    close: usize,
    depth: usize,
}

struct Edit {
    replaced: Range<usize>,
    with: String,
}

pub(super) struct LocalConfig {
    text: String,
    apps: Option<Block>,
}

fn tokens(text: &str) -> Option<Vec<Token>> {
    let bytes = text.as_bytes();
    let mut found = Vec::new();
    let mut at = 0;
    while let Some(&byte) = bytes.get(at) {
        match byte {
            b'{' => found.push(Token::Open),
            b'}' => found.push(Token::Close(at)),
            b'"' => {
                let start = at + 1;
                at = start;
                loop {
                    match *bytes.get(at)? {
                        b'"' => break,
                        b'\\' => at += 2,
                        _ => at += 1,
                    }
                }
                found.push(Token::Text(start..at));
            }
            _ => {}
        }
        at += 1;
    }
    Some(found)
}

fn block(tokens: &mut IntoIter<Token>, depth: usize, text_end: usize) -> Option<Block> {
    let mut pairs = Vec::new();
    loop {
        let key = match tokens.next() {
            None if depth == 0 => {
                return Some(Block {
                    pairs,
                    close: text_end,
                    depth,
                });
            }
            Some(Token::Close(close)) if depth > 0 => {
                return Some(Block {
                    pairs,
                    close,
                    depth,
                });
            }
            Some(Token::Text(key)) => key,
            None | Some(Token::Open | Token::Close(_)) => return None,
        };
        let value = match tokens.next()? {
            Token::Text(value) => Value::Text(value),
            Token::Open => Value::Block(block(tokens, depth + 1, text_end)?),
            Token::Close(_) => return None,
        };
        pairs.push(Pair { key, value });
    }
}

fn tabs(depth: usize) -> String {
    "\t".repeat(depth)
}

impl Block {
    fn named<'block>(
        &'block self,
        text: &'block str,
        name: &'block str,
    ) -> impl Iterator<Item = &'block Value> {
        self.pairs
            .iter()
            .filter(move |pair| text[pair.key.clone()].eq_ignore_ascii_case(name))
            .map(|pair| &pair.value)
    }

    fn blocks_named<'block>(
        &'block self,
        text: &'block str,
        name: &'block str,
    ) -> impl Iterator<Item = &'block Block> {
        self.named(text, name).filter_map(|value| match value {
            Value::Block(block) => Some(block),
            Value::Text(_) => None,
        })
    }

    fn texts_named<'block>(
        &'block self,
        text: &'block str,
        name: &'block str,
    ) -> impl Iterator<Item = Range<usize>> + 'block {
        self.named(text, name).filter_map(|value| match value {
            Value::Text(range) => Some(range.clone()),
            Value::Block(_) => None,
        })
    }

    fn line_start_of_close(&self, text: &str) -> usize {
        text[..self.close]
            .rfind('\n')
            .map_or(0, |newline| newline + 1)
    }

    fn into_apps(self, text: &str) -> Option<Block> {
        let mut found = self;
        for name in APPS_PATH {
            let at = found.pairs.iter().position(|pair| {
                matches!(pair.value, Value::Block(_))
                    && text[pair.key.clone()].eq_ignore_ascii_case(name)
            })?;
            let Value::Block(inner) = found.pairs.swap_remove(at).value else {
                return None;
            };
            found = inner;
        }
        Some(found)
    }
}

impl LocalConfig {
    #[must_use]
    pub(super) fn parse(text: String) -> Option<LocalConfig> {
        let mut tokens = tokens(&text)?.into_iter();
        let root = block(&mut tokens, 0, text.len())?;
        let apps = root.into_apps(&text);
        Some(LocalConfig { text, apps })
    }

    #[must_use]
    pub(super) fn text(&self) -> &str {
        &self.text
    }

    #[must_use]
    pub(super) fn launch_options(&self, app_id: &str) -> Option<&str> {
        let apps = self.apps.as_ref()?;
        let options = apps
            .blocks_named(&self.text, app_id)
            .find_map(|app| app.texts_named(&self.text, LAUNCH_OPTIONS).next())?;
        Some(&self.text[options])
    }

    #[must_use]
    pub(super) fn with(&self, games: &[String], wrapper: Wrapper) -> String {
        let Some(apps) = &self.apps else {
            return self.text.clone();
        };
        let mut edits = Vec::new();
        let mut new_apps = Vec::new();
        for app_id in games {
            let mut has_a_block = false;
            for app in apps.blocks_named(&self.text, app_id) {
                has_a_block = true;
                edits.extend(self.app_edit(app, wrapper));
            }
            let fresh = wrapper.applied_to("");
            if !has_a_block && !fresh.is_empty() {
                let outer = tabs(apps.depth);
                let inner = tabs(apps.depth + 1);
                new_apps.push(format!(
                    "{outer}\"{app_id}\"\n{outer}{{\n{inner}\"{LAUNCH_OPTIONS}\"\t\t\"{fresh}\"\n{outer}}}\n"
                ));
            }
        }
        if !new_apps.is_empty() {
            let at = apps.line_start_of_close(&self.text);
            edits.push(Edit {
                replaced: at..at,
                with: new_apps.concat(),
            });
        }
        edited(&self.text, edits)
    }

    fn app_edit(&self, app: &Block, wrapper: Wrapper) -> Option<Edit> {
        if let Some(options) = app.texts_named(&self.text, LAUNCH_OPTIONS).next() {
            let with = wrapper.applied_to(&self.text[options.clone()]);
            return Some(Edit {
                replaced: options,
                with,
            });
        }
        let fresh = wrapper.applied_to("");
        if fresh.is_empty() {
            return None;
        }
        let at = app.line_start_of_close(&self.text);
        Some(Edit {
            replaced: at..at,
            with: format!("{}\"{LAUNCH_OPTIONS}\"\t\t\"{fresh}\"\n", tabs(app.depth)),
        })
    }
}

fn edited(text: &str, mut edits: Vec<Edit>) -> String {
    edits.sort_by_key(|edit| edit.replaced.start);
    let mut result = String::with_capacity(text.len());
    let mut copied_to = 0;
    for edit in edits {
        result.push_str(&text[copied_to..edit.replaced.start]);
        result.push_str(&edit.with);
        copied_to = edit.replaced.end;
    }
    result.push_str(&text[copied_to..]);
    result
}

#[cfg(test)]
mod tests {
    use super::*;

    const CONFIG: &str = "\"UserLocalConfigStore\"\n{\n\t\"apps\"\n\t{\n\t\t\"70\"\t\t\"elsewhere\"\n\t}\n\t\"software\"\n\t{\n\t\t\"Valve\"\n\t\t{\n\t\t\t\"Steam\"\n\t\t\t{\n\t\t\t\t\"apps\"\n\t\t\t\t{\n\t\t\t\t\t\"70\"\n\t\t\t\t\t{\n\t\t\t\t\t\t\"LastPlayed\"\t\t\"1528825254\"\n\t\t\t\t\t\t\"LaunchOptions\"\t\t\"-console \\\"%command%\\\"\"\n\t\t\t\t\t}\n\t\t\t\t\t\"80\"\n\t\t\t\t\t{\n\t\t\t\t\t\t\"cloud\"\n\t\t\t\t\t\t{\n\t\t\t\t\t\t\t\"last_sync_state\"\t\t\"synchronized\"\n\t\t\t\t\t\t}\n\t\t\t\t\t}\n\t\t\t\t}\n\t\t\t\t\"Sync\"\t\t\"1\"\n\t\t\t}\n\t\t}\n\t}\n}\n";

    fn games(ids: &[&str]) -> Vec<String> {
        ids.iter().map(|id| (*id).to_string()).collect()
    }

    fn config(text: &str) -> LocalConfig {
        LocalConfig::parse(text.to_string()).unwrap()
    }

    #[test]
    fn launch_options_are_read_from_the_steam_apps_block_whatever_its_keys_case() {
        let read = config(CONFIG);
        assert_eq!(
            read.launch_options("70"),
            Some("-console \\\"%command%\\\"")
        );
        assert_eq!(read.launch_options("80"), None);
        assert_eq!(read.launch_options("90"), None);
    }

    #[test]
    fn turning_on_edits_options_adds_them_and_adds_missing_apps_and_keeps_the_rest() {
        let after = config(CONFIG).with(&games(&["70", "80", "90", "100"]), Wrapper::Added);
        let expected = CONFIG
            .replace(
                "\"-console \\\"%command%\\\"\"",
                "\"-console \\\"mars-game %command%\\\"\"",
            )
            .replace(
                "\t\t\t\t\t\t}\n\t\t\t\t\t}\n\t\t\t\t}\n",
                "\t\t\t\t\t\t}\n\t\t\t\t\t\t\"LaunchOptions\"\t\t\"mars-game %command%\"\n\t\t\t\t\t}\n\t\t\t\t\t\"90\"\n\t\t\t\t\t{\n\t\t\t\t\t\t\"LaunchOptions\"\t\t\"mars-game %command%\"\n\t\t\t\t\t}\n\t\t\t\t\t\"100\"\n\t\t\t\t\t{\n\t\t\t\t\t\t\"LaunchOptions\"\t\t\"mars-game %command%\"\n\t\t\t\t\t}\n\t\t\t\t}\n",
            );
        assert_eq!(after, expected);

        let again = config(&after);
        for app_id in ["70", "80", "90", "100"] {
            let options = again.launch_options(app_id).unwrap();
            assert!(
                options.contains("mars-game %command%"),
                "{app_id}: {options}"
            );
        }
        assert_eq!(again.with(&games(&["70", "80"]), Wrapper::Added), after);
    }

    #[test]
    fn turning_off_takes_it_out_and_adds_nothing() {
        let on = config(CONFIG).with(&games(&["70", "80", "90"]), Wrapper::Added);
        let off = config(&on).with(&games(&["70", "80", "90"]), Wrapper::Removed);
        let read = config(&off);
        assert_eq!(
            read.launch_options("70"),
            Some("-console \\\"%command%\\\"")
        );
        assert_eq!(read.launch_options("80"), Some(""));
        assert_eq!(read.launch_options("90"), Some(""));
        assert_eq!(
            config(CONFIG).with(&games(&["70", "90"]), Wrapper::Removed),
            CONFIG
        );
    }

    #[test]
    fn a_file_that_does_not_parse_is_not_read() {
        for broken in [
            "\"UserLocalConfigStore\"\n{\n\t\"a\"\t\t\"b\"\n",
            "\"UserLocalConfigStore\"\n{\n\t\"a\n}\n",
            "}\n",
        ] {
            assert!(LocalConfig::parse(broken.to_string()).is_none(), "{broken}");
        }
    }

    #[test]
    fn a_file_without_the_apps_block_is_left_as_it_is() {
        let text = "\"UserLocalConfigStore\"\n{\n\t\"friends\"\n\t{\n\t}\n}\n";
        assert_eq!(config(text).with(&games(&["70"]), Wrapper::Added), text);
    }
}
