mod acts;
pub(super) mod awake;
mod files;
#[cfg(test)]
mod goldens;
mod jump;
mod link;
mod popup;
mod remotes;
mod session;
pub(super) mod text;
mod view;
mod windows;

use std::collections::HashMap;
use std::fs;
use std::mem;
use std::path::PathBuf;
use std::time::Duration;

use mars_core_proto::Kind;
use rustix::process::Pid;
use rustix::process::PidfdFlags;
use tokio::sync::mpsc;
use tokio::sync::mpsc::UnboundedReceiver;
use tokio::sync::mpsc::UnboundedSender;
use tokio::task::JoinHandle;
use tokio::time::Instant;

use crate::hub::Shown;
use crate::mailbox::Cmd;
use crate::module::BoxFuture;
use crate::module::Ctx;
use crate::module::Module;
use crate::util::desktop;
use crate::util::inotify::Event;
use crate::util::inotify::Inotify;
use crate::util::inotify::Watch;
use crate::util::inotify::dir_changes;
use crate::util::send_if_listening;
use awake::Awake;
use popup::Popup;
use popup::Spell;
use remotes::Effect;
use remotes::RemoteTail;
use remotes::Remotes;
use session::Session;
use session::Status;

const RESCAN_SETTLE: Duration = Duration::from_millis(40);
const STEP_SETTLE: Duration = Duration::from_millis(400);
const TIMES_REFRESH: Duration = Duration::from_secs(30);
const WATCH_RETRY: Duration = Duration::from_secs(30);
const SEEN_WHEN_FIRST_NOTICED_DONE_FOR_S: f64 = 30.0 * 60.0;
const SEEN_FILE_NAME: &str = "claude-seen.json";
const VSCODE_FALLBACK_ICON: &str = "com.visualstudio.code";
const PANEL: &str = "claude";

pub(super) struct Claude;

impl Module for Claude {
    fn id(&self) -> &'static str {
        "claude"
    }

    fn topics(&self) -> Vec<(String, Kind)> {
        vec![
            ("claude.sessions".into(), Kind::List),
            ("claude.summary".into(), Kind::State),
            ("claude.popup".into(), Kind::State),
        ]
    }

    fn run(&self, ctx: Ctx) -> BoxFuture {
        Box::pin(async move { Box::pin(Watcher::new(ctx)?.run()).await })
    }
}

struct Paths {
    sessions: PathBuf,
    projects: PathBuf,
    seen: PathBuf,
}

fn paths() -> Paths {
    let config = std::env::var_os("CLAUDE_CONFIG_DIR")
        .filter(|v| !v.is_empty())
        .map_or_else(
            || PathBuf::from(std::env::var_os("HOME").unwrap_or_default()).join(".claude"),
            PathBuf::from,
        );
    Paths {
        sessions: config.join("sessions"),
        projects: config.join("projects"),
        seen: mars_core_proto::paths::runtime_dir()
            .join("mars-shell")
            .join(SEEN_FILE_NAME),
    }
}

struct Watcher {
    ctx: Ctx,
    paths: Paths,
    dir_watches: Inotify,
    sessions_watch: Option<i32>,
    seen_watch: Option<i32>,
    awake: Awake,
    awake_watch: Option<i32>,
    transcript_watches: Inotify,
    followed: HashMap<PathBuf, i32>,
    exits_tx: UnboundedSender<i32>,
    exits: UnboundedReceiver<i32>,
    exit_waits: HashMap<i32, JoinHandle<()>>,
    list: Vec<Session>,
    last_status: HashMap<String, Status>,
    seen: HashMap<String, f64>,
    auto_seen: HashMap<String, f64>,
    needed_you: u64,
    questions: u64,
    titles: files::Titles,
    remotes: Remotes,
    vscode_icons: Vec<String>,
    shown: bool,
    panel_open: bool,
    popup: Popup,
    rescan_at: Option<Instant>,
    step_at: Option<Instant>,
}

impl Watcher {
    fn new(ctx: Ctx) -> anyhow::Result<Watcher> {
        let (exits_tx, exits) = mpsc::unbounded_channel();
        let popup = Popup::default();
        ctx.quieters.register(ctx.id, Box::new(popup.quieter()));
        Ok(Watcher {
            paths: paths(),
            dir_watches: Inotify::new()?,
            sessions_watch: None,
            seen_watch: None,
            awake: Awake::new(awake::shell_runtime_dir(&ctx)),
            awake_watch: None,
            transcript_watches: Inotify::new()?,
            followed: HashMap::new(),
            exits_tx,
            exits,
            exit_waits: HashMap::new(),
            list: Vec::new(),
            last_status: HashMap::new(),
            seen: HashMap::new(),
            auto_seen: HashMap::new(),
            needed_you: 0,
            questions: 0,
            titles: files::Titles::default(),
            remotes: Remotes::new(&ctx),
            vscode_icons: vscode_icons(),
            shown: false,
            panel_open: false,
            popup,
            rescan_at: None,
            step_at: None,
            ctx,
        })
    }

    async fn run(mut self) -> anyhow::Result<()> {
        let mut shown_rx = self.ctx.shown();
        self.shown = panel_or_tooltip_shown(&shown_rx.borrow());
        self.panel_open = shown_rx.borrow().contains(PANEL);
        self.watch_dirs();
        self.reload_seen().await;
        self.rescan().await;
        let mut times = tokio::time::interval_at(Instant::now() + TIMES_REFRESH, TIMES_REFRESH);
        let mut watch_retry = tokio::time::interval_at(Instant::now() + WATCH_RETRY, WATCH_RETRY);
        loop {
            let watching = self.sessions_watch.is_some() && self.awake_watch.is_some();
            tokio::select! {
                events = self.dir_watches.events() => self.dirs_changed(&events?).await,
                Some(_) = self.exits.recv() => self.rescan_soon(),
                () = sleep_until(self.rescan_at) => {
                    self.rescan_at = None;
                    self.rescan().await;
                }
                events = self.transcript_watches.events(), if !self.followed.is_empty() => {
                    events?;
                    self.step_at.get_or_insert(Instant::now() + STEP_SETTLE);
                }
                Some(message) = self.remotes.messages.recv() => {
                    let effect = self.remotes.apply(message);
                    self.remote_changed(&effect);
                }
                Some(event) = self.remotes.window_events.recv() => {
                    self.remotes.on_window_event(&event);
                }
                () = sleep_until(self.remotes.look_at) => {
                    let effect = self.remotes.look(&self.ctx).await;
                    self.remote_changed(&effect);
                }
                () = sleep_until(self.awake.grace_at) => self.grace_over(),
                () = sleep_until(self.awake.check_at) => self.awake.check_while_held(&self.ctx),
                () = sleep_until(self.step_at) => {
                    self.step_at = None;
                    self.publish().await;
                }
                _ = times.tick(), if self.shown => self.publish().await,
                _ = watch_retry.tick(), if !watching => {
                    self.watch_dirs();
                    if self.sessions_watch.is_some() {
                        self.rescan().await;
                    }
                }
                changed = shown_rx.changed() => {
                    changed?;
                    self.panel_shown(shown_rx.borrow().contains(PANEL));
                    let now_shown = panel_or_tooltip_shown(&shown_rx.borrow());
                    if now_shown != self.shown {
                        self.shown = now_shown;
                        times.reset();
                        self.publish().await;
                    }
                }
                cmd = self.ctx.cmd() => self.answer(cmd).await,
            }
        }
    }

    fn panel_shown(&mut self, open: bool) {
        if open && !self.panel_open {
            self.popup.later();
            self.publish_popup();
        }
        self.panel_open = open;
    }

    fn publish_popup(&self) {
        self.ctx.state("claude.popup", self.popup.topic(&self.list));
    }

    fn rescan_soon(&mut self) {
        self.rescan_at.get_or_insert(Instant::now() + RESCAN_SETTLE);
    }

    fn remote_changed(&mut self, effect: &Effect) {
        match effect {
            Effect::Nothing => {}
            Effect::SessionsChanged => self.rescan_soon(),
            Effect::TailChanged => {
                if self.shown {
                    self.step_at.get_or_insert(Instant::now() + STEP_SETTLE);
                }
            }
        }
    }

    async fn dirs_changed(&mut self, events: &[Event]) {
        let mut seen_changed = false;
        let mut awake_changed = false;
        for event in events {
            let name = event.name.as_deref();
            if Some(event.wd) == self.sessions_watch {
                self.rescan_soon();
            }
            if Some(event.wd) == self.seen_watch && name == Some(SEEN_FILE_NAME) {
                seen_changed = true;
            }
            if Some(event.wd) == self.awake_watch
                && matches!(
                    name,
                    Some(awake::SLEEP_DUE_FILE_NAME | awake::LID_AWAKE_FILE_NAME)
                )
            {
                awake_changed = true;
            }
        }
        if seen_changed {
            self.reload_seen().await;
        }
        if awake_changed {
            self.refresh_awake();
        }
        if seen_changed || awake_changed {
            self.publish().await;
        }
    }

    async fn answer(&mut self, cmd: Cmd) {
        let reply = self.command(&cmd.verb, &cmd.args).await;
        cmd.reply.send(reply);
    }

    fn create_missing_sessions_dir(&self) {
        if !self.paths.sessions.exists() && self.ctx.acting().is_ok() {
            fs::create_dir_all(&self.paths.sessions).ok();
        }
    }

    fn watch_dirs(&mut self) {
        if self.sessions_watch.is_none() {
            self.create_missing_sessions_dir();
            self.sessions_watch = self
                .dir_watches
                .add(&self.paths.sessions, dir_changes())
                .ok();
        }
        if self.seen_watch.is_none()
            && let Some(dir) = self.paths.seen.parent()
        {
            self.seen_watch = self.dir_watches.add(dir, dir_changes()).ok();
        }
        if self.awake_watch.is_none() {
            self.awake_watch = self.dir_watches.add(&self.awake.dir, dir_changes()).ok();
        }
    }

    fn busy_here(&self) -> usize {
        self.list
            .iter()
            .filter(|s| s.host.is_empty() && s.status == Status::Busy)
            .count()
    }

    fn grace_over(&mut self) {
        let busy_here = self.busy_here();
        self.awake.grace_over(&self.ctx, busy_here);
    }

    fn refresh_awake(&mut self) {
        let busy_here = self.busy_here();
        self.awake.update(busy_here, view::busy_text(busy_here));
    }

    async fn reload_seen(&mut self) {
        let path = self.paths.seen.clone();
        let from_file = tokio::task::spawn_blocking(move || files::read_seen(&path))
            .await
            .unwrap_or_default();
        let mut seen = self.auto_seen.clone();
        seen.extend(from_file);
        self.seen = seen;
        for session in &mut self.list {
            session.unseen = unseen(session, &self.seen);
        }
        self.list.sort_by(Session::order);
    }

    fn note_status(&mut self, session: &mut Session, now: f64) {
        let was = self.last_status.get(&session.id).copied();
        let long_done_when_first_noticed = was.is_none()
            && !self.seen.contains_key(&session.id)
            && session.status == Status::Idle
            && now - session.since > SEEN_WHEN_FIRST_NOTICED_DONE_FOR_S;
        if long_done_when_first_noticed {
            self.seen.insert(session.id.clone(), session.since);
            self.auto_seen.insert(session.id.clone(), session.since);
        }
        session.unseen = unseen(session, &self.seen);
        if was.is_some_and(|was| was != session.status) && session.needs_you() {
            self.needed_you += 1;
            self.questions += u64::from(session.status == Status::Waiting);
        }
    }

    async fn rescan(&mut self) {
        let dir = self.paths.sessions.clone();
        let before: HashMap<i32, Session> = mem::take(&mut self.list)
            .into_iter()
            .filter(|s| s.host.is_empty())
            .map(|s| (s.pid, s))
            .collect();
        let Ok(found) =
            tokio::task::spawn_blocking(move || files::read_sessions(&dir, before)).await
        else {
            return;
        };
        let now = crate::util::now_s();
        let mut list: Vec<Session> = found.into_values().collect();
        list.extend(self.remotes.sessions());
        for session in &mut list {
            self.note_status(session, now);
        }
        self.last_status = list.iter().map(|s| (s.id.clone(), s.status)).collect();
        list.sort_by(Session::order);
        self.list = list;
        self.refresh_awake();
        self.wait_for_exits();
        self.titles.keep(&self.list);
        self.publish().await;
    }

    fn wait_for_exits(&mut self) {
        let live: Vec<i32> = self
            .list
            .iter()
            .filter(|s| s.host.is_empty())
            .map(|s| s.pid)
            .collect();
        self.exit_waits.retain(|pid, wait| {
            let keep = live.contains(pid);
            if !keep {
                wait.abort();
            }
            keep
        });
        for pid in live {
            if self.exit_waits.contains_key(&pid) {
                continue;
            }
            let Some(fd) = Pid::from_raw(pid)
                .and_then(|raw| rustix::process::pidfd_open(raw, PidfdFlags::empty()).ok())
                .and_then(|fd| crate::util::readable_fd(fd).ok())
            else {
                continue;
            };
            let exits = self.exits_tx.clone();
            let wait = self.ctx.spawn(async move {
                if fd.readable().await.is_ok() {
                    send_if_listening(&exits, pid);
                }
            });
            self.exit_waits.insert(pid, wait);
        }
    }

    async fn publish(&mut self) {
        let list = mem::take(&mut self.list);
        let projects = self.paths.projects.clone();
        let mut titles = mem::take(&mut self.titles);
        let remote_tails: Vec<Option<RemoteTail>> = list
            .iter()
            .map(|s| self.remotes.tail(&s.host, &s.id))
            .collect();
        let read = tokio::task::spawn_blocking(move || {
            let tails: Vec<files::Tail> = list
                .iter()
                .zip(&remote_tails)
                .map(|(s, remote)| titles.describe(&projects, s, remote.as_ref()))
                .collect();
            let transcripts: Vec<Option<PathBuf>> = list
                .iter()
                .map(|s| files::transcript(&projects, s).filter(|_| s.host.is_empty()))
                .collect();
            (list, titles, tails, transcripts)
        })
        .await;
        let Ok((list, titles, tails, transcripts)) = read else {
            return;
        };
        self.list = list;
        self.titles = titles;
        let shown: Vec<view::Shown> = self
            .list
            .iter()
            .zip(tails)
            .map(|(session, tail)| view::Shown {
                session,
                title: tail.title,
                prompt: tail.prompt,
                doing: tail.doing,
            })
            .collect();
        let unnoticed = self.unnoticed(&shown);
        let now = crate::util::now_s();
        self.ctx.list(
            "claude.sessions",
            view::rows(&shown, now, &self.vscode_icons),
        );
        let mut summary = view::summary(&shown, now, self.needed_you, self.questions);
        summary["lid_awake"] = self.awake.lid_awake().into();
        self.ctx.state("claude.summary", summary);
        let working_transcripts: Vec<PathBuf> = if self.shown {
            self.list
                .iter()
                .zip(transcripts)
                .filter(|(session, _)| session.status != Status::Idle)
                .filter_map(|(_, path)| path)
                .collect()
        } else {
            Vec::new()
        };
        self.follow(working_transcripts);
        self.notice_asks(&unnoticed).await;
    }

    async fn notice_asks(&mut self, unnoticed: &[(Session, String)]) {
        let views = popup::views_of(unnoticed).await;
        self.popup.notice(&self.list, &views, self.panel_open);
        self.publish_popup();
    }

    fn unnoticed(&self, shown: &[view::Shown]) -> Vec<(Session, String)> {
        if self.panel_open {
            return Vec::new();
        }
        let fresh: Vec<Spell> = self
            .popup
            .unnoticed(&self.list)
            .into_iter()
            .map(Spell::of)
            .collect();
        shown
            .iter()
            .filter(|x| fresh.contains(&Spell::of(x.session)))
            .map(|x| (x.session.clone(), x.title.clone()))
            .collect()
    }

    fn follow(&mut self, wanted: Vec<PathBuf>) {
        let watches = &self.transcript_watches;
        self.followed.retain(|path, wd| {
            let keep = wanted.contains(path);
            if !keep {
                watches.remove(*wd);
            }
            keep
        });
        for path in wanted {
            if self.followed.contains_key(&path) {
                continue;
            }
            if let Ok(wd) = self
                .transcript_watches
                .add(&path, Watch::MODIFY | Watch::CLOSE_WRITE)
            {
                self.followed.insert(path, wd);
            }
        }
    }
}

fn panel_or_tooltip_shown(shown: &Shown) -> bool {
    shown.contains(PANEL) || shown.contains("claude.tooltip")
}

fn unseen(session: &Session, seen: &HashMap<String, f64>) -> bool {
    session.status == Status::Idle
        && !session.fresh()
        && seen.get(&session.id) != Some(&session.since)
}

async fn sleep_until(at: Option<Instant>) {
    match at {
        Some(at) => tokio::time::sleep_until(at).await,
        None => std::future::pending().await,
    }
}

fn vscode_icons() -> Vec<String> {
    let ids = desktop::VSCODE_DESKTOP_IDS.map(String::from);
    let app = desktop::find(&ids, &desktop::data_dirs(), &desktop::languages());
    let mut icons: Vec<String> = app.and_then(|a| a.icon).into_iter().collect();
    if !icons.iter().any(|icon| icon == VSCODE_FALLBACK_ICON) {
        icons.push(VSCODE_FALLBACK_ICON.into());
    }
    icons
}
