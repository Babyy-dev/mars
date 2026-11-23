use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::Duration;

use serde_json::{Value, json};
use tokio::sync::watch;
use tokio::task::JoinSet;
use tokio::time::Instant;

use super::archive::unlocked::Unlocked;
use super::archive::{self, Archives};
use super::commands;
use super::details;
use super::filter::{FilterName, RowFilter};
use super::folders::{FolderView, Folders, Publishing};
use super::index::SessionBus;
use super::listing;
use super::memory::{self, Memory};
use super::mime::MimeDb;
use super::pages;
use super::picks::{self, PickEnd, Picks};
use super::places::{self, Mode};
use super::recent::{self, DeviceFinds, Found};
use super::search::Search;
use super::trash::Trashed;
use super::{Done, answered};
use crate::mailbox::{Cmd, CmdError, Reply};
use crate::module::Ctx;
use crate::options::Profile;
use crate::util::arrivals::ArrivalBoard;
use crate::util::file_chooser::PickArgs;
use crate::util::jobs::{StopFlag, StopOnDrop};
use crate::util::{random_hex, sleep_until, xdg};

const NO_UI_FOR: Duration = Duration::from_secs(10);
const NO_UI_FOR_IN_TESTS: Duration = Duration::from_secs(1);
const DROP_TABLES_AFTER: Duration = Duration::from_secs(30);
const SCAN_LIMIT: Duration = Duration::from_secs(3);
const FILE_SYSTEM_LIMIT: Duration = Duration::from_secs(2);
const UNDO_LASTS: Duration = Duration::from_mins(10);

struct Recents {
    filter: FilterName,
    local: Vec<Found>,
    devices: Vec<Found>,
    partial: bool,
    _scans: StopOnDrop,
}

struct Undo {
    items: Vec<Trashed>,
    until: Instant,
}

pub(super) struct Serving {
    ctx: Ctx,
    folders: Folders,
    archives: Archives,
    recents: HashMap<String, Recents>,
    searches: HashMap<String, StopOnDrop>,
    picks: Picks,
    jobs: JoinSet<Done>,
    mime: Option<Arc<MimeDb>>,
    memory: Option<Memory>,
    drop_tables_at: Option<Instant>,
    undo: HashMap<String, Undo>,
    bus: Option<SessionBus>,
    arrivals: ArrivalBoard,
    arrivals_changed: watch::Receiver<()>,
}

fn topic_args(topic: &str) -> Vec<String> {
    mars_core_proto::topic::split(topic)
        .map(|(_, args)| args)
        .unwrap_or_default()
}

impl Serving {
    pub(super) fn new(ctx: Ctx, arrivals: ArrivalBoard, unlocked: Unlocked) -> Serving {
        let no_ui_for = if ctx.opts.profile == Profile::Test {
            NO_UI_FOR_IN_TESTS
        } else {
            NO_UI_FOR
        };
        let picks = Picks::new(ctx.hub.clone(), ctx.id, no_ui_for);
        Serving {
            folders: Folders::default(),
            archives: Archives::new(
                archive::password::Prompter {
                    hub: ctx.hub.clone(),
                    owner: ctx.id,
                },
                archive::unpack::copies_root(&ctx.opts),
                unlocked,
            ),
            recents: HashMap::new(),
            searches: HashMap::new(),
            picks,
            jobs: JoinSet::new(),
            mime: None,
            memory: None,
            drop_tables_at: None,
            undo: HashMap::new(),
            bus: None,
            arrivals_changed: arrivals.subscribe(),
            arrivals,
            ctx,
        }
    }

    pub(super) async fn run(mut self) -> anyhow::Result<()> {
        loop {
            let give_up_at = self.picks.give_up_at();
            tokio::select! {
                cmd = self.ctx.cmd() => self.answer(cmd).await,
                events = self.folders.events() => self.folders.note_events(events?),
                () = sleep_until(self.folders.flush_at()) => {
                    let mime = self.mime().await;
                    self.folders.flush(&mut self.jobs, &mime);
                    for archive in self.folders.take_touched_archives() {
                        self.archives.reread(&archive, &mut self.jobs);
                    }
                }
                Some(done) = self.jobs.join_next(), if !self.jobs.is_empty() => {
                    if let Ok(done) = done {
                        self.finished(done).await;
                    }
                }
                Ok(()) = self.arrivals_changed.changed() => self.publish_all_folders(),
                () = self.picks.ui_changed() => self.picks.note_ui(),
                () = sleep_until(give_up_at) => self.picks.give_up(),
                () = sleep_until(self.drop_tables_at) => {
                    self.mime = None;
                    self.memory = None;
                    self.bus = None;
                    self.drop_tables_at = None;
                }
            }
            self.settle_idle();
        }
    }

    fn in_use(&self) -> bool {
        !(self.folders.is_empty()
            && self.recents.is_empty()
            && self.searches.is_empty()
            && self.picks.is_empty())
    }

    fn settle_idle(&mut self) {
        let holds_tables = self.mime.is_some() || self.memory.is_some() || self.bus.is_some();
        if self.in_use() || !holds_tables {
            self.drop_tables_at = None;
        } else {
            self.drop_tables_at
                .get_or_insert_with(|| Instant::now() + DROP_TABLES_AFTER);
        }
        let now = Instant::now();
        self.undo.retain(|_, undo| undo.until > now);
    }

    async fn mime(&mut self) -> Arc<MimeDb> {
        if let Some(mime) = &self.mime {
            return Arc::clone(mime);
        }
        let loaded = Arc::new(
            tokio::task::spawn_blocking(MimeDb::load)
                .await
                .unwrap_or_default(),
        );
        self.mime = Some(Arc::clone(&loaded));
        loaded
    }

    async fn memory(&mut self) -> &mut Memory {
        if self.memory.is_none() {
            let read = tokio::task::spawn_blocking(|| Memory::read(&memory::file())).await;
            self.memory = Some(read.unwrap_or_default());
        }
        self.memory.get_or_insert_with(Memory::default)
    }

    async fn save_memory(&self) {
        let Some(memory) = &self.memory else {
            return;
        };
        let memory = memory.clone();
        let written = tokio::task::spawn_blocking(move || memory.write(&memory::file())).await;
        if let Ok(Err(error)) = written {
            log::warn!(
                "files: couldn't write {}: {error}",
                memory::file().display()
            );
        }
    }

    fn row_filter(&self, name: &FilterName) -> RowFilter {
        match name {
            FilterName::All => RowFilter::All,
            FilterName::Folders => RowFilter::Folders,
            FilterName::Pick { pick, index } => self
                .picks
                .filter(pick, *index)
                .map_or(RowFilter::All, RowFilter::Pick),
        }
    }

    fn publish_folder(&self, path: &Path) {
        self.publishing(|with| self.folders.publish_folder(path, with));
    }

    fn publish_all_folders(&self) {
        self.publishing(|with| self.folders.publish_all(with));
    }

    fn publishing(&self, publish: impl FnOnce(&Publishing)) {
        let (Some(mime), Some(memory)) = (&self.mime, &self.memory) else {
            return;
        };
        let filter = |name: &FilterName| self.row_filter(name);
        publish(&Publishing {
            ctx: &self.ctx,
            mime,
            memory,
            filter: &filter,
            arrivals: &self.arrivals,
        });
    }

    async fn finished(&mut self, done: Done) {
        match done {
            Done::Listed {
                path,
                generation,
                listing,
                facts,
            } => {
                if self.folders.listed(&path, generation, listing, facts) {
                    self.publish_folder(&path);
                }
            }
            Done::Changed {
                path,
                generation,
                entries,
                facts,
            } => {
                if self.folders.changed(&path, generation, entries, facts) {
                    self.publish_folder(&path);
                }
            }
            Done::InArchive { .. } | Done::ArchiveStep { .. } => self.archive_finished(done).await,
            Done::Unpacked {
                path,
                reply,
                result,
            } => self.unpack_finished(path, reply, result),
            Done::Sidebar { topic, value } => {
                if self.folders.is_sidebar(&topic) {
                    self.ctx.state(&topic, value);
                }
            }
            Done::LocalRecents { topic, found } => {
                if let Some(recents) = self.recents.get_mut(&topic) {
                    recents.partial |= found.is_none();
                    recents.local = found.unwrap_or_default();
                }
                self.publish_recents(&topic).await;
            }
            Done::DeviceRecents { topic, found } => {
                if let Some(recents) = self.recents.get_mut(&topic) {
                    recents.partial |= found.partial;
                    recents.devices = found.found;
                }
                self.publish_recents(&topic).await;
            }
            Done::Trashed { reply, result } => self.trashed(reply, result),
            Done::Untrashed { reply, done } => self.untrashed(reply, done),
            Done::Finished => {}
        }
    }

    async fn archive_finished(&mut self, done: Done) {
        let archive = match done {
            Done::InArchive {
                path,
                generation,
                inside,
            } => {
                let archive = inside.archive.clone();
                self.archives
                    .follow(path, generation, inside, &mut self.jobs);
                archive
            }
            Done::ArchiveStep {
                archive,
                generation,
                step,
            } => {
                if !self
                    .archives
                    .stepped(archive.clone(), generation, step, &mut self.jobs)
                {
                    return;
                }
                archive
            }
            _ => return,
        };
        self.show_archive(&archive).await;
    }

    async fn show_archive(&mut self, archive: &Path) {
        let mime = self.mime().await;
        for (folder, generation, shown) in self.archives.shown(archive, &mime) {
            if self.folders.show_archive_folder(&folder, generation, shown) {
                self.publish_folder(&folder);
            }
        }
        self.folders.watch_archives(&self.archives.archives());
    }

    fn drop_closed_archives(&mut self) {
        let dropped = self
            .archives
            .keep_only(|folder| self.folders.is_open(folder));
        if dropped.is_empty() {
            return;
        }
        self.folders.watch_archives(&self.archives.archives());
        let copies = self.archives.copies().to_path_buf();
        self.jobs.spawn_blocking(move || {
            for archive in &dropped {
                archive::unpack::forget_copies(&copies, archive);
            }
            Done::Finished
        });
    }

    async fn answer_unpack(&mut self, cmd: Cmd) {
        let path = match commands::absolute(&cmd.args, "path") {
            Ok(path) => path,
            Err(error) => return cmd.reply.err(error),
        };
        let most = cmd.args["preview"]
            .as_bool()
            .unwrap_or(false)
            .then_some(listing::LARGEST_PREVIEWED_BYTES);
        self.unpack(path, most, cmd.reply).await;
    }

    async fn unpack(&mut self, path: PathBuf, most: Option<u64>, reply: Reply) {
        let mime = self.mime().await;
        let asked = archive::unpack::Unpacking {
            password: self.archives.password_for(&path),
            copies: self.archives.copies().to_path_buf(),
            path: path.clone(),
            most,
        };
        self.jobs.spawn(async move {
            Done::Unpacked {
                result: archive::unpack::unpacked(asked, mime).await,
                path,
                reply,
            }
        });
    }

    fn unpack_finished(&mut self, path: PathBuf, reply: Reply, result: Result<Value, CmdError>) {
        match result {
            Err(error) if error.code == "encrypted" => {
                self.archives.wait_for_password(path, reply);
            }
            result => {
                if result.is_ok() {
                    self.archives.unpacked(&path);
                }
                reply.send(result);
            }
        }
    }

    async fn answer_password(&mut self, cmd: Cmd) {
        let Cmd { args, reply, .. } = cmd;
        let prompt = args["id"].as_str().unwrap_or_default().to_string();
        let Some(text) = args["text"].as_str().map(str::to_string) else {
            return reply.err(CmdError::bad_request("text: the password".into()));
        };
        let waiting = self.archives.answered(&prompt, text, &mut self.jobs);
        reply.ok(json!({}));
        for archive::password::Waiting { path, reply } in waiting {
            self.unpack(path, None, reply).await;
        }
    }

    fn cancel_password(&mut self, cmd: Cmd) {
        let prompt = cmd.args["id"].as_str().unwrap_or_default();
        self.archives.canceled(prompt);
        cmd.reply.ok(json!({}));
    }

    fn asks_for_password(&self, cmd: &Cmd) -> bool {
        cmd.args["id"]
            .as_str()
            .is_some_and(|prompt| self.archives.asks_in(prompt))
    }

    async fn publish_recents(&mut self, topic: &str) {
        let mime = self.mime().await;
        let Some(recents) = self.recents.get(topic) else {
            return;
        };
        let filter = self.row_filter(&recents.filter);
        let rows = recent::rows(
            &recents.local,
            &recents.devices,
            recents.partial,
            &filter,
            &mime,
        );
        self.ctx.list(topic, rows);
    }

    async fn answer(&mut self, cmd: Cmd) {
        match cmd.verb.as_str() {
            "topic.open" => self.open_topic(&cmd.args).await,
            "topic.close" => self.close_topic(&cmd.args),
            "files.pick" => self.start_pick(cmd).await,
            "files.pick_cancel" => self.cancel_pick(cmd),
            "prompt.answer" if self.asks_for_password(&cmd) => self.answer_password(cmd).await,
            "prompt.cancel" if self.asks_for_password(&cmd) => self.cancel_password(cmd),
            "prompt.answer" => self.answer_pick(cmd).await,
            "prompt.cancel" => self.end_pick_unanswered(cmd).await,
            "files.view" | "files.order" | "files.hidden" => self.remember_choice(cmd).await,
            "files.check_name" => self.answer_blocking(cmd, commands::check_name),
            "files.resolve" => self.answer_blocking(cmd, commands::resolve),
            "files.details" => self.answer_details(cmd).await,
            "files.peek" => self.answer_peek(cmd).await,
            "files.page" => self.answer_page(cmd).await,
            "files.unpack" => self.answer_unpack(cmd).await,
            "files.mkdir" | "files.rename" | "files.delete" | "files.pin" | "files.unpin"
            | "files.trash" | "files.untrash" => self.act(cmd),
            verb => cmd
                .reply
                .err(CmdError::unknown(format!("no command {verb}"))),
        }
    }

    fn answer_blocking(&mut self, cmd: Cmd, answer: fn(&Value) -> Result<Value, CmdError>) {
        let Cmd { args, reply, .. } = cmd;
        self.jobs
            .spawn_blocking(move || answered(reply, answer(&args)));
    }

    async fn answer_details(&mut self, cmd: Cmd) {
        let mime = self.mime().await;
        let Cmd { args, reply, .. } = cmd;
        self.jobs.spawn_blocking(move || {
            let answer = commands::absolute(&args, "path").and_then(|path| {
                details::details(&path, &mime)
                    .map_err(|error| CmdError::new("failed", error.to_string()))
            });
            answered(reply, answer)
        });
    }

    async fn answer_peek(&mut self, cmd: Cmd) {
        let mime = self.mime().await;
        let Cmd { args, reply, .. } = cmd;
        self.jobs.spawn_blocking(move || {
            let answer = commands::absolute(&args, "path").and_then(|path| {
                details::peek(&path, &mime)
                    .map_err(|error| CmdError::new("failed", error.to_string()))
            });
            answered(reply, answer)
        });
    }

    async fn answer_page(&mut self, cmd: Cmd) {
        let mime = self.mime().await;
        let Cmd { args, reply, .. } = cmd;
        self.jobs.spawn(async move {
            let answer = match commands::absolute(&args, "path") {
                Ok(path) => pages::first_page(&path, &mime).await,
                Err(error) => Err(error),
            };
            answered(reply, answer)
        });
    }

    fn act(&mut self, cmd: Cmd) {
        if let Err(refusal) = self.ctx.acting() {
            return cmd.reply.err(refusal);
        }
        let answer: fn(&Value) -> Result<Value, CmdError> = match cmd.short() {
            "mkdir" => commands::mkdir,
            "rename" => commands::rename,
            "delete" => commands::delete,
            "pin" => commands::pin,
            "unpin" => commands::unpin,
            "trash" => return self.start_trash(cmd),
            _ => return self.untrash(cmd),
        };
        self.answer_blocking(cmd, answer);
    }

    fn start_trash(&mut self, cmd: Cmd) {
        let paths = match commands::entries(&cmd.args, "paths") {
            Ok(paths) => paths,
            Err(error) => return cmd.reply.err(error),
        };
        let reply = cmd.reply;
        self.jobs.spawn_blocking(move || Done::Trashed {
            reply,
            result: commands::trash(&paths),
        });
    }

    fn kept_undo(&mut self, items: Vec<Trashed>) -> Option<String> {
        if items.is_empty() {
            return None;
        }
        let token = random_hex();
        let until = Instant::now() + UNDO_LASTS;
        self.undo.insert(token.clone(), Undo { items, until });
        Some(token)
    }

    fn trashed(&mut self, reply: Reply, result: Result<Vec<Trashed>, commands::TrashFailure>) {
        match result {
            Ok(items) => {
                let count = items.len();
                let token = self.kept_undo(items);
                reply.ok(json!({"undo": token, "count": count}));
            }
            Err(failure) => {
                let token = self.kept_undo(failure.moved);
                reply.err(failure.error.with_detail(json!({"undo": token})));
            }
        }
    }

    fn untrash(&mut self, cmd: Cmd) {
        let token = cmd
            .args
            .get("undo")
            .and_then(Value::as_str)
            .unwrap_or_default();
        let Some(undo) = self.undo.remove(token) else {
            return cmd
                .reply
                .err(CmdError::not_found("that can no longer be undone".into()));
        };
        let reply = cmd.reply;
        self.jobs.spawn_blocking(move || Done::Untrashed {
            reply,
            done: commands::untrash(undo.items),
        });
    }

    fn untrashed(&mut self, reply: Reply, done: commands::Untrashed) {
        let token = self.kept_undo(done.left);
        match done.problem {
            None => reply.ok(json!({"paths": done.restored})),
            Some(problem) => {
                reply.err(problem.with_detail(json!({"paths": done.restored, "undo": token})));
            }
        }
    }

    async fn remember_choice(&mut self, cmd: Cmd) {
        let args = &cmd.args;
        let short = cmd.short().to_string();
        let memory = self.memory().await;
        let chosen = match short.as_str() {
            "view" => match (args["path"].as_str(), args["view"].as_str()) {
                (Some(path), Some(view @ ("list" | "grid" | "columns"))) => {
                    memory.set_view(path, view);
                    Ok(())
                }
                _ => Err("path and view: list, grid or columns"),
            },
            "order" => match args["order"]
                .as_str()
                .filter(|order| order.parse::<super::order::Order>().is_ok())
            {
                Some(order) => {
                    memory.set_order(order);
                    Ok(())
                }
                None => Err("order: name, modified, size or kind, -desc for descending"),
            },
            _ => match args["shown"].as_bool() {
                Some(shown) => {
                    memory.set_hidden_shown(shown);
                    Ok(())
                }
                None => Err("shown: a bool"),
            },
        };
        if let Err(why) = chosen {
            return cmd.reply.err(CmdError::bad_request(why.into()));
        }
        self.save_memory().await;
        self.publish_all_folders();
        cmd.reply.ok(json!({}));
    }

    async fn open_topic(&mut self, args: &Value) {
        let topic = args["topic"].as_str().unwrap_or_default().to_string();
        let family = topic
            .split_once('/')
            .map_or(topic.as_str(), |(family, _)| family)
            .to_string();
        let parts = topic_args(&topic);
        let mime = self.mime().await;
        let recent = self.memory().await.recent_folders();
        self.folders.set_recent_folders(recent, &mut self.jobs);
        let opened = match (family.as_str(), parts.as_slice()) {
            ("files.places", [mode]) => mode
                .parse::<Mode>()
                .map(|mode| self.folders.open_sidebar(&topic, mode, &mut self.jobs)),
            ("files.place", [path]) if path.starts_with('/') => {
                self.folders
                    .open_place(&topic, PathBuf::from(path), &mut self.jobs, &mime);
                Ok(())
            }
            ("files.folder", [order, hidden, filter, path]) if path.starts_with('/') => {
                folder_view(order, hidden, filter, path)
                    .map(|view| self.folders.open_view(&topic, view, &mut self.jobs, &mime))
            }
            ("files.recent", [filter]) => filter
                .parse()
                .map(|filter| self.open_recents(&topic, filter, &mime)),
            ("files.search", [filter, path, query]) if path.starts_with('/') => {
                let hidden_shown = self.memory.as_ref().is_some_and(Memory::hidden_shown);
                filter.parse().map(|filter: FilterName| {
                    let search = Search {
                        topic: topic.clone(),
                        root: PathBuf::from(path),
                        query: query.trim().to_string(),
                        hidden_shown,
                        filter: self.row_filter(&filter),
                        mime: Arc::clone(&mime),
                        hub: self.ctx.hub.clone(),
                        bus: self.bus.get_or_insert_with(SessionBus::default).clone(),
                    };
                    self.open_search(&topic, search);
                })
            }
            _ => Err(()),
        };
        let shows_a_folder = family == "files.folder" || family == "files.place";
        if let (Ok(()), true, Some(path)) = (&opened, shows_a_folder, parts.last()) {
            self.publish_folder(Path::new(path));
        }
        if opened.is_err() {
            log::info!("files: {topic} names nothing to show");
            if family == "files.places" || family == "files.place" {
                self.ctx.state(&topic, json!({"error": "failed"}));
            } else {
                self.ctx.list(&topic, Vec::new());
            }
        }
    }

    fn open_recents(&mut self, topic: &str, filter: FilterName, mime: &Arc<MimeDb>) {
        let mut scans = StopOnDrop::default();
        let stop = scans.flag();
        let local_mime = Arc::clone(mime);
        let local_topic = topic.to_string();
        let local_stop = stop.clone();
        scans.owns(self.jobs.spawn(async move {
            let found = bounded(&local_stop, move |stop| {
                recent::newest_local(&local_mime, stop)
            })
            .await;
            Done::LocalRecents {
                topic: local_topic,
                found,
            }
        }));
        let device_mime = Arc::clone(mime);
        let device_topic = topic.to_string();
        scans.owns(self.jobs.spawn(async move {
            let found = on_devices(device_mime, stop).await;
            Done::DeviceRecents {
                topic: device_topic,
                found,
            }
        }));
        self.recents.insert(
            topic.to_string(),
            Recents {
                filter,
                local: Vec::new(),
                devices: Vec::new(),
                partial: false,
                _scans: scans,
            },
        );
    }

    fn open_search(&mut self, topic: &str, search: Search) {
        let mut owner = StopOnDrop::default();
        let stop = owner.flag();
        if search.query.is_empty() {
            search.hub.set_list(topic, Vec::new());
        } else {
            owner.owns(self.jobs.spawn(async move {
                search.run(stop).await;
                Done::Finished
            }));
        }
        self.searches.insert(topic.to_string(), owner);
    }

    fn close_topic(&mut self, args: &Value) {
        let topic = args["topic"].as_str().unwrap_or_default();
        self.recents.remove(topic);
        self.searches.remove(topic);
        self.folders.close(topic);
        self.drop_closed_archives();
    }

    async fn start_pick(&mut self, cmd: Cmd) {
        let Cmd { args, reply, .. } = cmd;
        let mut args: PickArgs = match serde_json::from_value(args) {
            Ok(args) => args,
            Err(error) => return reply.err(CmdError::bad_request(format!("files.pick: {error}"))),
        };
        args.app = picks::named(args.app, &self.ctx.hub).await;
        let request = match picks::request(args) {
            Ok(request) => request,
            Err(error) => return reply.err(error),
        };
        self.mime().await;
        let candidates = request.start_folders(self.memory().await);
        let folder = within_limit(move || candidates.into_iter().find(|folder| folder.is_dir()))
            .await
            .flatten()
            .unwrap_or_else(xdg::home);
        self.memory().await;
        let memory = self.memory.get_or_insert_with(Memory::default);
        self.picks.add(request, memory, &folder, reply);
    }

    fn cancel_pick(&mut self, cmd: Cmd) {
        let token = cmd
            .args
            .get("pick")
            .and_then(Value::as_str)
            .unwrap_or_default();
        self.picks.cancel_by_token(token);
        cmd.reply.ok(json!({}));
    }

    async fn answer_pick(&mut self, cmd: Cmd) {
        let Cmd { args, reply, .. } = cmd;
        let end = match pick_end(args) {
            Ok(end) => end,
            Err(error) => return reply.err(error),
        };
        let mime = self.mime().await;
        let asked = match self.picks.asked(&end) {
            Ok(asked) => asked,
            Err(error) => return reply.err(error),
        };
        let filter = asked.filter;
        let paths = within_limit(move || asked.paths(&mime))
            .await
            .unwrap_or_else(|| {
                Err(CmdError::new(
                    "timeout",
                    "the chosen place didn't answer in time".into(),
                ))
            });
        let ending = match paths.and_then(|paths| self.picks.answer(&end, filter, paths)) {
            Ok(ending) => ending,
            Err(error) => return reply.err(error),
        };
        let memory = self.memory().await;
        memory.remember_app(&ending.memory_key, ending.remembered);
        if let Some(folder) = &ending.answered_in {
            memory.remember_folder(folder, crate::util::now_ms());
        }
        let recent = memory.recent_folders();
        self.folders.set_recent_folders(recent, &mut self.jobs);
        self.save_memory().await;
        reply.ok(json!({}));
    }

    async fn end_pick_unanswered(&mut self, cmd: Cmd) {
        let Cmd { args, reply, .. } = cmd;
        let ending = match pick_end(args).and_then(|end| self.picks.cancel(&end)) {
            Ok(ending) => ending,
            Err(error) => return reply.err(error),
        };
        let memory = self.memory().await;
        let mut remembered = ending.remembered;
        if remembered.folder.is_none() {
            remembered.folder = memory
                .app(&ending.memory_key)
                .and_then(|app| app.folder.clone());
        }
        memory.remember_app(&ending.memory_key, remembered);
        self.save_memory().await;
        reply.ok(json!({}));
    }
}

fn pick_end(args: Value) -> Result<PickEnd, CmdError> {
    serde_json::from_value(args)
        .map_err(|error| CmdError::bad_request(format!("the pick's answer: {error}")))
}

fn folder_view(order: &str, hidden: &str, filter: &str, path: &str) -> Result<FolderView, ()> {
    let hidden_shown = match hidden {
        "shown" => true,
        "hidden" => false,
        _ => return Err(()),
    };
    Ok(FolderView {
        order: order.parse()?,
        hidden_shown,
        filter: filter.parse()?,
        path: PathBuf::from(path),
    })
}

async fn within_limit<T: Send + 'static>(work: impl FnOnce() -> T + Send + 'static) -> Option<T> {
    tokio::time::timeout(FILE_SYSTEM_LIMIT, tokio::task::spawn_blocking(work))
        .await
        .ok()
        .and_then(Result::ok)
}

async fn bounded<T: Send + 'static>(
    stop: &StopFlag,
    scan: impl FnOnce(&StopFlag) -> T + Send + 'static,
) -> Option<T> {
    let scan_stop = stop.clone();
    let scanning = tokio::task::spawn_blocking(move || scan(&scan_stop));
    let found = tokio::time::timeout(SCAN_LIMIT, scanning)
        .await
        .ok()
        .and_then(Result::ok);
    if found.is_none() {
        stop.set();
    }
    found
}

async fn on_devices(mime: Arc<MimeDb>, stop: StopFlag) -> DeviceFinds {
    let Some(devices) = within_limit(places::devices).await else {
        return DeviceFinds {
            found: Vec::new(),
            partial: true,
        };
    };
    let mut scans = JoinSet::new();
    for device in devices {
        let mime = Arc::clone(&mime);
        let stop = stop.clone();
        scans.spawn(async move {
            bounded(&stop, move |stop| {
                recent::newest_on_device(&device.path, &mime, stop)
            })
            .await
        });
    }
    let mut finds = DeviceFinds {
        found: Vec::new(),
        partial: false,
    };
    while let Some(scanned) = scans.join_next().await {
        match scanned.ok().flatten() {
            Some(found) => finds.found.extend(found),
            None => finds.partial = true,
        }
    }
    finds
}
