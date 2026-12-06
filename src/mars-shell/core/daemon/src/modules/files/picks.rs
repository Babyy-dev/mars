use std::ffi::OsStr;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::Duration;

use serde::Deserialize;
use serde_json::{Value, json};
use tokio::time::Instant;

use super::filter::{FilterName, PickFilter, RowFilter};
use super::memory::{AppMemory, Memory};
use super::mime::MimeDb;
use super::naming;
use crate::hub::{Follower, Hub};
use crate::mailbox::{CmdError, Reply};
use crate::util::file_chooser::{AskingApp, Choice, PICK, PickAnswer, PickArgs, PickMode};
use crate::util::{desktop, wire_path, xdg};

const UI_TOPIC: &str = "ui.shown";
const ACTIVE_WINDOW_TOPIC: &str = "hypr.active";
const MNEMONIC: char = '_';
const NO_APP_NAME: &str = "An app";

fn default_accept(mode: PickMode) -> &'static str {
    match mode {
        PickMode::Open => "Open",
        PickMode::Save | PickMode::SaveMany => "Save",
        PickMode::Folder => "Select",
    }
}

fn fallback_folder(mode: PickMode) -> Option<PathBuf> {
    match mode {
        PickMode::Open => xdg::user_dir_named("DOWNLOAD"),
        PickMode::Save | PickMode::SaveMany => xdg::user_dir_named("DOCUMENTS"),
        PickMode::Folder => None,
    }
}

#[must_use]
pub(super) fn without_mnemonics(label: &str) -> String {
    let mut plain = String::with_capacity(label.len());
    let mut characters = label.chars().peekable();
    while let Some(character) = characters.next() {
        if character != MNEMONIC {
            plain.push(character);
        } else if characters.next_if_eq(&MNEMONIC).is_some() {
            plain.push(MNEMONIC);
        }
    }
    plain
}

fn accept_label(args: &PickArgs) -> String {
    args.accept
        .as_deref()
        .map(without_mnemonics)
        .filter(|label| !label.trim().is_empty())
        .unwrap_or_else(|| default_accept(args.mode).to_string())
}

pub(super) async fn named(app: AskingApp, hub: &Hub) -> AskingApp {
    if !app.name.is_empty() {
        return app;
    }
    let active_class = || {
        let active = hub.get(ACTIVE_WINDOW_TOPIC)?;
        let class = active.get("class")?.as_str()?;
        (!class.is_empty()).then(|| class.to_string())
    };
    let Some(id) = app.id.filter(|id| !id.is_empty()).or_else(active_class) else {
        return AskingApp {
            name: NO_APP_NAME.into(),
            ..AskingApp::default()
        };
    };
    let looked_up = id.clone();
    let found = tokio::task::spawn_blocking(move || desktop::installed_apps().app_for(&looked_up))
        .await
        .ok()
        .flatten();
    match found {
        Some(found) => AskingApp {
            id: Some(id),
            name: found.display_name,
            icon: found.icon,
        },
        None => AskingApp {
            name: id.clone(),
            id: Some(id),
            icon: None,
        },
    }
}

pub(super) struct Pick {
    prompt: String,
    token: Option<String>,
    mode: PickMode,
    memory_key: String,
    multiple: bool,
    filters: Vec<Arc<PickFilter>>,
    filter: Option<usize>,
    names: Vec<String>,
    choices: Vec<Choice>,
    reply: Reply,
}

pub(super) struct Request {
    args: PickArgs,
    memory_key: String,
    filters: Vec<Arc<PickFilter>>,
}

fn absolute(path: Option<PathBuf>) -> Option<PathBuf> {
    path.filter(|path| path.is_absolute())
}

fn check_names(args: &PickArgs) -> Result<(), CmdError> {
    if args.mode == PickMode::SaveMany && args.names.is_empty() {
        return Err(CmdError::bad_request("names: at least one name".into()));
    }
    if let Some((name, problem)) = args
        .names
        .iter()
        .find_map(|name| naming::problem(OsStr::new(name)).map(|problem| (name, problem)))
    {
        return Err(CmdError::bad_request(format!(
            "names: {name:?} has a problem: {}",
            problem.as_str()
        )));
    }
    Ok(())
}

pub(super) fn request(mut args: PickArgs) -> Result<Request, CmdError> {
    check_names(&args)?;
    let filters = args
        .filters
        .iter()
        .map(|filter| Arc::new(PickFilter::from(filter)))
        .collect::<Vec<_>>();
    args.filter = args
        .filter
        .filter(|at| *at < filters.len())
        .or((!filters.is_empty()).then_some(0));
    args.folder = absolute(args.folder.take());
    args.file = absolute(args.file.take());
    let memory_key = match (&args.key, &args.app.id) {
        (Some(key), _) => format!("shell:{key}"),
        (None, id) => format!("app:{}", id.as_deref().unwrap_or_default()),
    };
    Ok(Request {
        args,
        memory_key,
        filters,
    })
}

impl Request {
    #[must_use]
    pub(super) fn start_folders(&self, memory: &Memory) -> Vec<PathBuf> {
        self.args
            .file
            .as_deref()
            .and_then(Path::parent)
            .map(Path::to_path_buf)
            .into_iter()
            .chain(self.args.folder.clone())
            .chain(
                memory
                    .app(&self.memory_key)
                    .and_then(|app| app.folder.clone()),
            )
            .chain(fallback_folder(self.args.mode))
            .collect()
    }

    #[must_use]
    pub(super) fn prompt_row(&self, memory: &Memory, folder: &Path) -> Value {
        let args = &self.args;
        let remembered = memory.app(&self.memory_key);
        let name = args
            .file
            .as_deref()
            .and_then(Path::file_name)
            .map(|name| name.to_string_lossy().into_owned())
            .or_else(|| args.name.clone());
        let filters: Vec<Value> = self
            .filters
            .iter()
            .map(|filter| json!({"name": filter.name}))
            .collect();
        json!({
            "mode": args.mode,
            "title": args.title.as_deref().unwrap_or(default_accept(args.mode)),
            "accept": accept_label(args),
            "multiple": args.multiple,
            "names": args.names,
            "app": {"name": args.app.name, "icon": args.app.icon},
            "filters": filters,
            "filter": args.filter,
            "choices": args.choices.iter().map(Choice::shown).collect::<Vec<Value>>(),
            "folder": wire_path::wire_path(folder),
            "name": name,
            "width": remembered.and_then(|app| app.width),
            "height": remembered.and_then(|app| app.height),
            "order": memory.order(),
            "hidden": memory.hidden_shown(),
        })
    }

    #[must_use]
    fn into_pick(self, prompt: String, reply: Reply) -> Pick {
        Pick {
            prompt,
            token: self.args.pick,
            mode: self.args.mode,
            memory_key: self.memory_key,
            multiple: self.args.multiple,
            filter: self.args.filter,
            filters: self.filters,
            names: self.args.names,
            choices: self.args.choices,
            reply,
        }
    }
}

#[derive(Debug, Default, Deserialize)]
#[serde(default)]
pub(super) struct PickEnd {
    pub id: String,
    #[serde(default, with = "wire_path::many")]
    paths: Vec<PathBuf>,
    filter: Option<usize>,
    #[serde(default, with = "wire_path::maybe")]
    folder: Option<PathBuf>,
    name: Option<String>,
    width: Option<u32>,
    height: Option<u32>,
    choices: Vec<(String, String)>,
    replace: bool,
}

pub(super) struct Ending {
    pub memory_key: String,
    pub remembered: AppMemory,
    pub answered_in: Option<PathBuf>,
}

fn ending(pick: &Pick, end: &PickEnd, folder: Option<PathBuf>) -> Ending {
    Ending {
        memory_key: pick.memory_key.clone(),
        remembered: AppMemory {
            folder: folder.or_else(|| absolute(end.folder.clone())),
            width: end.width,
            height: end.height,
            used: crate::util::now_ms(),
        },
        answered_in: None,
    }
}

pub(super) struct Picks {
    hub: Hub,
    owner: &'static str,
    no_ui_for: Duration,
    open: Vec<Pick>,
    starting: Vec<Starting>,
    started: u64,
    ui: Option<Follower>,
    give_up_at: Option<Instant>,
}

struct Starting {
    ticket: u64,
    token: Option<String>,
}

impl Picks {
    #[must_use]
    pub(super) fn new(hub: Hub, owner: &'static str, no_ui_for: Duration) -> Picks {
        Picks {
            hub,
            owner,
            no_ui_for,
            open: Vec::new(),
            starting: Vec::new(),
            started: 0,
            ui: None,
            give_up_at: None,
        }
    }

    #[must_use]
    pub(super) fn is_empty(&self) -> bool {
        self.open.is_empty() && self.starting.is_empty()
    }

    pub(super) fn starting(&mut self, token: Option<String>) -> u64 {
        self.started += 1;
        self.starting.push(Starting {
            ticket: self.started,
            token,
        });
        self.started
    }

    pub(super) fn started(&mut self, ticket: u64) -> bool {
        let before = self.starting.len();
        self.starting.retain(|starting| starting.ticket != ticket);
        self.starting.len() < before
    }

    #[must_use]
    pub(super) fn give_up_at(&self) -> Option<Instant> {
        self.give_up_at
    }

    pub(super) async fn ui_changed(&mut self) {
        match &mut self.ui {
            Some(ui) => {
                ui.changed_topics().await;
            }
            None => std::future::pending().await,
        }
    }

    pub(super) fn add(&mut self, request: Request, memory: &Memory, folder: &Path, reply: Reply) {
        let row = request.prompt_row(memory, folder);
        let prompt = self.hub.prompt_add(self.owner, PICK, &row);
        self.open.push(request.into_pick(prompt, reply));
        self.note_ui();
    }

    pub(super) fn note_ui(&mut self) {
        if self.open.is_empty() {
            self.ui = None;
            self.give_up_at = None;
            return;
        }
        if self.ui.is_none() {
            self.ui = Some(self.hub.follow(&[UI_TOPIC]));
        }
        let here = self
            .hub
            .get(UI_TOPIC)
            .and_then(|shown| shown.get("ui").and_then(Value::as_bool))
            .unwrap_or_default();
        if here {
            self.give_up_at = None;
        } else {
            self.give_up_at
                .get_or_insert_with(|| Instant::now() + self.no_ui_for);
        }
    }

    pub(super) fn give_up(&mut self) {
        for pick in self.open.drain(..) {
            self.hub.prompt_remove(&pick.prompt);
            pick.reply.err(CmdError::unavailable(
                "no ui came to show the file picker".into(),
            ));
        }
        self.note_ui();
    }

    #[must_use]
    pub(super) fn row_filter(&self, name: &FilterName) -> RowFilter {
        match name {
            FilterName::All => RowFilter::All,
            FilterName::Folders => RowFilter::Folders,
            FilterName::Pick { pick, index } => self
                .filter(pick, *index)
                .map_or(RowFilter::All, RowFilter::Pick),
        }
    }

    #[must_use]
    fn filter(&self, prompt: &str, index: usize) -> Option<Arc<PickFilter>> {
        let pick = self.open.iter().find(|pick| pick.prompt == prompt)?;
        pick.filters.get(index).map(Arc::clone)
    }

    fn take(&mut self, at: usize) -> Pick {
        let pick = self.open.remove(at);
        self.hub.prompt_remove(&pick.prompt);
        self.note_ui();
        pick
    }

    pub(super) fn cancel_by_token(&mut self, token: &str) {
        self.starting
            .retain(|starting| starting.token.as_deref() != Some(token));
        let Some(at) = self
            .open
            .iter()
            .position(|pick| pick.token.as_deref() == Some(token))
        else {
            return;
        };
        self.take(at)
            .reply
            .err(CmdError::canceled("the app closed its request".into()));
    }

    pub(super) fn cancel(&mut self, end: &PickEnd) -> Result<Ending, CmdError> {
        let at = self.position(&end.id)?;
        let pick = self.take(at);
        let ending = ending(&pick, end, None);
        pick.reply
            .err(CmdError::canceled("nothing was chosen".into()));
        Ok(ending)
    }

    fn position(&self, prompt: &str) -> Result<usize, CmdError> {
        self.open
            .iter()
            .position(|pick| pick.prompt == prompt)
            .ok_or_else(|| CmdError::not_found(format!("no pick {prompt}")))
    }

    pub(super) fn asked(&self, end: &PickEnd) -> Result<Asked, CmdError> {
        let pick = &self.open[self.position(&end.id)?];
        let filter = end
            .filter
            .or(pick.filter)
            .filter(|at| *at < pick.filters.len());
        Ok(Asked {
            rules: Rules {
                mode: pick.mode,
                multiple: pick.multiple,
                filters: pick.filters.clone(),
                names: pick.names.clone(),
            },
            chosen: end.paths.clone(),
            name: end.name.clone(),
            filter,
            replace: end.replace,
        })
    }

    pub(super) fn answer(
        &mut self,
        end: &PickEnd,
        filter: Option<usize>,
        paths: Vec<PathBuf>,
    ) -> Result<Ending, CmdError> {
        let at = self.position(&end.id)?;
        let mode = self.open[at].mode;
        let folder = paths.first().and_then(|path| match mode {
            PickMode::Open | PickMode::Save | PickMode::SaveMany => {
                path.parent().map(Path::to_path_buf)
            }
            PickMode::Folder => Some(path.clone()),
        });
        let answer = PickAnswer {
            paths,
            filter,
            choices: self.open[at]
                .choices
                .iter()
                .map(|choice| choice.answered(&end.choices))
                .collect(),
        };
        let answered = serde_json::to_value(&answer)
            .map_err(|error| CmdError::new("internal", format!("the answer: {error}")))?;
        let pick = self.take(at);
        let mut ending = ending(&pick, end, folder.clone());
        ending.answered_in = folder;
        pick.reply.ok(answered);
        Ok(ending)
    }
}

pub(super) struct Asked {
    rules: Rules,
    chosen: Vec<PathBuf>,
    name: Option<String>,
    pub filter: Option<usize>,
    replace: bool,
}

impl Asked {
    pub(super) fn paths(&self, mime: &MimeDb) -> Result<Vec<PathBuf>, CmdError> {
        let chosen = Chosen {
            paths: &self.chosen,
            name: self.name.as_deref(),
        };
        self.rules
            .answered_paths(chosen, self.filter, self.replace, mime)
    }
}

struct Chosen<'a> {
    paths: &'a [PathBuf],
    name: Option<&'a str>,
}

struct Rules {
    mode: PickMode,
    multiple: bool,
    filters: Vec<Arc<PickFilter>>,
    names: Vec<String>,
}

impl Rules {
    fn answered_paths(
        &self,
        Chosen {
            paths: chosen,
            name,
        }: Chosen<'_>,
        filter: Option<usize>,
        replace: bool,
        mime: &MimeDb,
    ) -> Result<Vec<PathBuf>, CmdError> {
        if chosen.is_empty() || chosen.iter().any(|path| !path.is_absolute()) {
            return Err(CmdError::bad_request("paths: absolute paths".into()));
        }
        if chosen.len() > 1 && !(self.mode == PickMode::Open && self.multiple) {
            return Err(CmdError::new(
                "one_only",
                "only one path can be chosen here".into(),
            ));
        }
        match self.mode {
            PickMode::Open => {
                for path in chosen {
                    self.check_openable(path, filter, mime)?;
                }
                Ok(chosen.to_vec())
            }
            PickMode::Folder => {
                if !chosen[0].is_dir() {
                    return Err(refused_path("not_folder", "is not a folder", &chosen[0]));
                }
                Ok(chosen.to_vec())
            }
            PickMode::Save => {
                let name = typed_name(name)?;
                writable_folder(&chosen[0])?;
                let paths = vec![chosen[0].join(name)];
                check_overwrite(&paths, replace)?;
                Ok(paths)
            }
            PickMode::SaveMany => {
                writable_folder(&chosen[0])?;
                let paths: Vec<PathBuf> =
                    self.names.iter().map(|name| chosen[0].join(name)).collect();
                check_overwrite(&paths, replace)?;
                Ok(paths)
            }
        }
    }

    fn check_openable(
        &self,
        path: &Path,
        filter: Option<usize>,
        mime: &MimeDb,
    ) -> Result<(), CmdError> {
        let Ok(metadata) = path.metadata() else {
            return Err(refused_path("missing", "doesn't exist", path));
        };
        if metadata.is_dir() {
            return Err(refused_path("is_folder", "is a folder", path));
        }
        let name = path
            .file_name()
            .map(|name| name.to_string_lossy())
            .unwrap_or_default();
        let fits = filter
            .and_then(|at| self.filters.get(at))
            .is_none_or(|filter| filter.takes(&name, mime.by_name(&name), mime));
        if !fits {
            return Err(refused_path("filtered", "doesn't match the filter", path));
        }
        Ok(())
    }
}

fn typed_name(name: Option<&str>) -> Result<&str, CmdError> {
    let name = name.ok_or_else(|| CmdError::bad_request("name: the typed name".into()))?;
    match naming::problem(OsStr::new(name)) {
        Some(problem) => Err(CmdError::new(
            "name_problem",
            format!("the name has a problem: {}", problem.as_str()),
        )
        .with_detail(json!({"problem": problem.as_str()}))),
        None => Ok(name),
    }
}

fn refused_path(code: &'static str, why: &str, path: &Path) -> CmdError {
    CmdError::new(code, format!("{} {why}", path.display()))
        .with_detail(json!({"path": wire_path::wire_path(path)}))
}

fn shown_names<'a>(paths: impl Iterator<Item = &'a PathBuf>) -> Vec<String> {
    paths
        .filter_map(|path| path.file_name())
        .map(|name| name.to_string_lossy().into_owned())
        .collect()
}

fn check_overwrite(paths: &[PathBuf], replace: bool) -> Result<(), CmdError> {
    let folders = shown_names(paths.iter().filter(|path| path.is_dir()));
    if !folders.is_empty() {
        return Err(CmdError::new(
            "folder_clash",
            format!("{} would replace a folder", folders.join(", ")),
        )
        .with_detail(json!({"names": folders})));
    }
    let clashes = shown_names(paths.iter().filter(|path| path.symlink_metadata().is_ok()));
    if replace || clashes.is_empty() {
        return Ok(());
    }
    Err(CmdError::new(
        "exists",
        format!(
            "{} already exists and the answer didn't say replace",
            clashes.join(", ")
        ),
    )
    .with_detail(json!({"names": clashes})))
}

fn writable_folder(folder: &Path) -> Result<(), CmdError> {
    if naming::folder_takes_files(folder) {
        Ok(())
    } else {
        Err(refused_path("read_only", "can't be written to", folder))
    }
}
