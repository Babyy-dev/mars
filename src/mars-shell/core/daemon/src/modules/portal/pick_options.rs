use std::ffi::OsStr;
use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};
use zbus::zvariant::{DeserializeDict, SerializeDict, Type};

use crate::util::file_chooser::{self, AskingApp, Filter, Pattern, PickAnswer, PickArgs, PickMode};
use crate::util::file_uri;

const GLOB: u32 = 0;
const MIME: u32 = 1;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Method {
    OpenFile,
    SaveFile,
    SaveFiles,
}

#[derive(Clone, Debug, PartialEq, Eq, Deserialize, Serialize, Type)]
#[zvariant(crate = "zbus::zvariant")]
pub(super) struct WirePattern {
    kind: u32,
    text: String,
}

#[derive(Clone, Debug, PartialEq, Eq, Deserialize, Serialize, Type)]
#[zvariant(crate = "zbus::zvariant")]
pub(super) struct WireFilter {
    name: String,
    patterns: Vec<WirePattern>,
}

#[derive(Clone, Debug, PartialEq, Eq, Deserialize, Type)]
#[zvariant(crate = "zbus::zvariant")]
pub(super) struct ChoiceOption {
    id: String,
    label: String,
}

#[derive(Clone, Debug, PartialEq, Eq, Deserialize, Type)]
#[zvariant(crate = "zbus::zvariant")]
pub(super) struct Choice {
    id: String,
    label: String,
    options: Vec<ChoiceOption>,
    default: String,
}

impl From<Choice> for file_chooser::Choice {
    fn from(choice: Choice) -> file_chooser::Choice {
        let options = choice.options.into_iter();
        file_chooser::Choice(
            choice.id,
            choice.label,
            options.map(|option| (option.id, option.label)).collect(),
            choice.default,
        )
    }
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Type)]
#[zvariant(crate = "zbus::zvariant")]
pub(super) struct ChoiceAnswer {
    id: String,
    value: String,
}

#[derive(Debug, Default, DeserializeDict, Type)]
#[zvariant(signature = "a{sv}", crate = "zbus::zvariant")]
pub(super) struct ChooserOptions {
    accept_label: Option<String>,
    multiple: Option<bool>,
    directory: Option<bool>,
    filters: Option<Vec<WireFilter>>,
    current_filter: Option<WireFilter>,
    choices: Option<Vec<Choice>>,
    current_folder: Option<Vec<u8>>,
    current_name: Option<String>,
    current_file: Option<Vec<u8>>,
    files: Option<Vec<Vec<u8>>>,
}

#[derive(Debug, Default, PartialEq, Eq, SerializeDict, Type)]
#[zvariant(signature = "a{sv}", crate = "zbus::zvariant")]
pub(super) struct Results {
    uris: Option<Vec<String>>,
    current_filter: Option<WireFilter>,
    choices: Option<Vec<ChoiceAnswer>>,
    writable: Option<bool>,
}

pub(super) struct Asked {
    pub method: Method,
    pub pick: String,
    pub app: AskingApp,
    pub title: String,
    pub options: ChooserOptions,
}

pub(super) struct Pick {
    pub args: PickArgs,
    filters: Vec<WireFilter>,
    offers_choices: bool,
}

fn utf8_path_of(bytes: &[u8]) -> Option<PathBuf> {
    let end = bytes
        .iter()
        .position(|&byte| byte == 0)
        .unwrap_or(bytes.len());
    std::str::from_utf8(&bytes[..end])
        .ok()
        .filter(|path| !path.is_empty())
        .map(PathBuf::from)
}

fn name_of(bytes: &[u8]) -> String {
    let end = bytes
        .iter()
        .position(|&byte| byte == 0)
        .unwrap_or(bytes.len());
    String::from_utf8_lossy(&bytes[..end]).into_owned()
}

fn filter_of(wire: &WireFilter) -> Filter {
    let patterns = wire
        .patterns
        .iter()
        .filter_map(|pattern| match pattern.kind {
            GLOB => Some(Pattern::Glob(pattern.text.clone())),
            MIME => Some(Pattern::Mime(pattern.text.clone())),
            _ => None,
        });
    Filter {
        name: wire.name.clone(),
        patterns: patterns.collect(),
    }
}

fn index_of(filters: &mut Vec<WireFilter>, current: Option<WireFilter>) -> Option<usize> {
    let current = current?;
    if let Some(at) = filters.iter().position(|filter| *filter == current) {
        return Some(at);
    }
    filters.push(current);
    Some(filters.len() - 1)
}

fn mode(method: Method, options: &ChooserOptions) -> PickMode {
    match method {
        Method::OpenFile if options.directory == Some(true) => PickMode::Folder,
        Method::OpenFile => PickMode::Open,
        Method::SaveFile => PickMode::Save,
        Method::SaveFiles => PickMode::SaveMany,
    }
}

struct StartPlace {
    file: Option<PathBuf>,
    folder: Option<PathBuf>,
    name: Option<String>,
}

impl StartPlace {
    fn of(method: Method, options: &ChooserOptions) -> StartPlace {
        let file = match method {
            Method::SaveFile => options.current_file.as_deref().and_then(utf8_path_of),
            Method::OpenFile | Method::SaveFiles => None,
        };
        let folder = file
            .as_deref()
            .and_then(Path::parent)
            .map(Path::to_path_buf)
            .or_else(|| options.current_folder.as_deref().and_then(utf8_path_of));
        let name = match method {
            Method::SaveFile => file
                .as_deref()
                .and_then(Path::file_name)
                .and_then(OsStr::to_str)
                .map(str::to_string)
                .or_else(|| options.current_name.clone()),
            Method::OpenFile | Method::SaveFiles => None,
        };
        StartPlace { file, folder, name }
    }
}

impl Pick {
    pub(super) fn of(asked: Asked) -> Pick {
        let Asked {
            method,
            pick,
            app,
            title,
            options,
        } = asked;
        let mut filters = options.filters.clone().unwrap_or_default();
        let filter = index_of(&mut filters, options.current_filter.clone());
        let StartPlace { file, folder, name } = StartPlace::of(method, &options);
        let names = match method {
            Method::SaveFiles => options
                .files
                .iter()
                .flatten()
                .map(|name| name_of(name))
                .collect(),
            Method::OpenFile | Method::SaveFile => Vec::new(),
        };
        let choices = file_chooser::Choice::offered(
            options
                .choices
                .clone()
                .unwrap_or_default()
                .into_iter()
                .map(file_chooser::Choice::from)
                .collect(),
        );
        let args = PickArgs {
            mode: mode(method, &options),
            pick: Some(pick),
            app,
            title: Some(title),
            accept: options.accept_label,
            multiple: method == Method::OpenFile && options.multiple == Some(true),
            filters: filters.iter().map(filter_of).collect(),
            filter,
            folder,
            file,
            name,
            names,
            choices,
            ..PickArgs::default()
        };
        Pick {
            offers_choices: !args.choices.is_empty(),
            args,
            filters,
        }
    }

    fn chosen_filter(&self, answer: &PickAnswer) -> Option<WireFilter> {
        self.filters.get(answer.filter?).cloned()
    }

    fn chosen_choices(&self, answer: &PickAnswer) -> Option<Vec<ChoiceAnswer>> {
        self.offers_choices.then(|| {
            answer
                .choices
                .iter()
                .map(|(id, value)| ChoiceAnswer {
                    id: id.clone(),
                    value: value.clone(),
                })
                .collect()
        })
    }

    pub(super) fn results(&self, answer: &PickAnswer) -> Results {
        let uris = answer.paths.iter().map(|path| file_uri::uri_of_path(path));
        Results {
            uris: Some(uris.collect()),
            current_filter: self.chosen_filter(answer),
            choices: self.chosen_choices(answer),
            writable: Some(true),
        }
    }
}

#[cfg(test)]
mod tests {
    use serde_json::{Value, json};

    use super::*;

    fn args_of(pick: &Pick) -> Value {
        serde_json::to_value(&pick.args).unwrap_or_default()
    }

    fn answer(answer: Value) -> PickAnswer {
        serde_json::from_value(answer).unwrap_or_default()
    }

    fn glob(text: &str) -> WirePattern {
        WirePattern {
            kind: GLOB,
            text: text.into(),
        }
    }

    fn mime(text: &str) -> WirePattern {
        WirePattern {
            kind: MIME,
            text: text.into(),
        }
    }

    fn filter(name: &str, patterns: Vec<WirePattern>) -> WireFilter {
        WireFilter {
            name: name.into(),
            patterns,
        }
    }

    fn asked(method: Method, options: ChooserOptions) -> Asked {
        Asked {
            method,
            pick: "/request/1".into(),
            app: AskingApp::of_id("org.example.App"),
            title: "Open".into(),
            options,
        }
    }

    fn with_nul(text: &str) -> Vec<u8> {
        let mut bytes = text.as_bytes().to_vec();
        bytes.push(0);
        bytes
    }

    #[test]
    fn open_file_options_become_a_pick() {
        let images = filter(
            "Images",
            vec![
                glob("*.png"),
                mime("image/jpeg"),
                WirePattern {
                    kind: 7,
                    text: "?".into(),
                },
            ],
        );
        let options = ChooserOptions {
            accept_label: Some("_Open".into()),
            multiple: Some(true),
            filters: Some(vec![filter("All", vec![glob("*")]), images.clone()]),
            current_filter: Some(images),
            current_folder: Some(with_nul("/home/me/Pictures")),
            ..ChooserOptions::default()
        };
        let pick = Pick::of(asked(Method::OpenFile, options));
        assert_eq!(
            args_of(&pick),
            json!({
                "pick": "/request/1",
                "mode": "open",
                "app": {"id": "org.example.App"},
                "title": "Open",
                "accept": "_Open",
                "multiple": true,
                "filters": [
                    {"name": "All", "patterns": [{"glob": "*"}]},
                    {"name": "Images", "patterns": [{"glob": "*.png"}, {"mime": "image/jpeg"}]},
                ],
                "filter": 1,
                "folder": "/home/me/Pictures",
            })
        );
    }

    #[test]
    fn a_folder_pick_and_a_current_filter_missing_from_the_list() {
        let options = ChooserOptions {
            directory: Some(true),
            filters: Some(vec![filter("Text", vec![glob("*.txt")])]),
            current_filter: Some(filter("Logs", vec![glob("*.log")])),
            ..ChooserOptions::default()
        };
        let pick = Pick::of(asked(Method::OpenFile, options));
        assert_eq!(args_of(&pick)["mode"], "folder");
        assert_eq!(args_of(&pick)["multiple"], false);
        assert_eq!(args_of(&pick)["filters"][1]["name"], "Logs");
        assert_eq!(args_of(&pick)["filter"], 1);
        let results = pick.results(&answer(json!({"paths": ["/tmp/x"], "filter": 1})));
        assert_eq!(
            results.current_filter,
            Some(filter("Logs", vec![glob("*.log")]))
        );
    }

    #[test]
    fn save_file_takes_its_folder_and_name_from_the_current_file() {
        let options = ChooserOptions {
            accept_label: Some("Save __as".into()),
            current_name: Some("Untitled.txt".into()),
            current_folder: Some(with_nul("/tmp")),
            current_file: Some(with_nul("/home/me/notes/today.md")),
            ..ChooserOptions::default()
        };
        let pick = Pick::of(asked(Method::SaveFile, options));
        assert_eq!(args_of(&pick)["mode"], "save");
        assert_eq!(args_of(&pick)["accept"], "Save __as");
        assert_eq!(args_of(&pick)["folder"], "/home/me/notes");
        assert_eq!(args_of(&pick)["name"], "today.md");
        assert_eq!(args_of(&pick)["file"], "/home/me/notes/today.md");
        assert_eq!(args_of(&pick)["multiple"], false);
    }

    #[test]
    fn save_files_sends_each_name() {
        let options = ChooserOptions {
            files: Some(vec![with_nul("a.txt"), with_nul("b c.txt")]),
            ..ChooserOptions::default()
        };
        let pick = Pick::of(asked(Method::SaveFiles, options));
        assert_eq!(args_of(&pick)["mode"], "save_many");
        assert_eq!(args_of(&pick)["names"], json!(["a.txt", "b c.txt"]));
        let results = pick.results(&answer(
            json!({"paths": ["/home/me/Out/a.txt", "/home/me/Out/b c.txt"]}),
        ));
        let uris = ["file:///home/me/Out/a.txt", "file:///home/me/Out/b%20c.txt"];
        assert_eq!(results.uris, Some(uris.map(String::from).to_vec()));
    }

    #[test]
    fn choices_pass_through_and_come_back_as_answered() {
        let choice = |id: &str, default: &str| Choice {
            id: id.into(),
            label: id.into(),
            options: vec![ChoiceOption {
                id: "x".into(),
                label: "X".into(),
            }],
            default: default.into(),
        };
        let options = ChooserOptions {
            choices: Some(vec![
                choice("encoding", "utf8"),
                choice("reencode", "false"),
            ]),
            ..ChooserOptions::default()
        };
        let pick = Pick::of(asked(Method::OpenFile, options));
        assert_eq!(
            args_of(&pick)["choices"][0],
            json!(["encoding", "encoding", [["x", "X"]], "utf8"])
        );
        let answered_choices =
            json!({"paths": ["/a"], "choices": [["encoding", "utf8"], ["reencode", "true"]]});
        let results = pick.results(&answer(answered_choices));
        let answered = |id: &str, value: &str| ChoiceAnswer {
            id: id.into(),
            value: value.into(),
        };
        assert_eq!(
            results,
            Results {
                uris: Some(vec!["file:///a".into()]),
                current_filter: None,
                choices: Some(vec![
                    answered("encoding", "utf8"),
                    answered("reencode", "true")
                ]),
                writable: Some(true),
            }
        );
    }
}
