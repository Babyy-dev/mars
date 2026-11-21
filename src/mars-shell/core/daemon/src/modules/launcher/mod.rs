mod act;
#[cfg(test)]
mod act_goldens;
mod act_runner;
mod ago;
mod apps;
pub(crate) mod calc;
mod extras;
#[cfg(test)]
mod goldens;
mod live;
mod lookup;
mod page_search;
mod pages;
mod places;
mod projects;
mod query;
mod row;
mod settings;
mod shell_words;
mod shortcuts;
mod shown_results;
mod steam;
mod tabs;
mod text;
mod things;
mod timer_commands;
mod timer_file;
mod timer_units;
pub(super) mod timers;
pub(super) mod when;
mod zen_tabs;

use std::collections::BTreeSet;
use std::collections::VecDeque;
use std::env;
use std::path::Path;
use std::path::PathBuf;
use std::process::Stdio;
use std::sync::Arc;
use std::time::Duration;

use jiff::tz::TimeZone;
use mars_core_proto::Kind;
use serde_json::Value;
use serde_json::json;
use tokio::process::Command;
use tokio::sync::mpsc;
use tokio::sync::mpsc::UnboundedReceiver;
use tokio::sync::mpsc::UnboundedSender;
use tokio::task;
use tokio::time;
use tokio::time::Instant;

use crate::hub::Follower;
use crate::mailbox::Cmd;
use crate::mailbox::CmdError;
use crate::module::BoxFuture;
use crate::module::Ctx;
use crate::module::Module;
use crate::modules::hypr;
use crate::util;
use crate::util::desktop;
use crate::util::http;
use crate::util::http::Http;
use crate::util::send_if_listening;
use crate::util::steam::installed;
use page_search::PageAnswer;
use page_search::PageSearch;
use places::Snapshot;
use query::Index;
use query::Joined;
use row::Row;
use shown_results::Asked;
use shown_results::ShownResults;
use things::Thing;
use timer_commands::Timekeeper;
use zen_tabs::OpenTabs;
use zen_tabs::TabsArrived;

const SLOW_AFTER_TYPING_STOPS: Duration = Duration::from_millis(250);
const QALC_TIMEOUT: Duration = Duration::from_secs(2);
const QALC_ANSWERS_KEPT: usize = 64;
const LOOKUPS_KEPT: usize = 64;

pub(super) struct Launcher;

impl Module for Launcher {
    fn id(&self) -> &'static str {
        "launcher"
    }

    fn topics(&self) -> Vec<(String, Kind)> {
        vec![("launcher.results".into(), Kind::State)]
    }

    fn run(&self, ctx: Ctx) -> BoxFuture {
        Box::pin(async move { Runner::new(ctx).await.run().await })
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum SlowSide {
    Pending,
    Settled,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Selection {
    Keep,
    KeepUnlessNewFirst,
    Reset,
}

struct SlowQuery {
    generation: i64,
    text: String,
}

struct QalcAnswer {
    query: String,
    line: String,
}

struct SlowAnswer {
    asked: SlowQuery,
    qalc: Option<QalcAnswer>,
    looked_up: Vec<Row>,
}

struct LookedUp {
    text: String,
    rows: Vec<Row>,
}

struct Collected {
    index: Index,
    things_by_source: Vec<Vec<Thing>>,
    timer_things: Vec<Thing>,
    zen: Option<Snapshot>,
}

struct Runner {
    ctx: Ctx,
    collected: Collected,
    tz: TimeZone,
    generation: i64,
    text: String,
    slow_rows: Vec<Row>,
    pages: PageSearch,
    tabs: OpenTabs,
    slow_at: Option<Instant>,
    qalc: Option<PathBuf>,
    qalc_answers: VecDeque<QalcAnswer>,
    http: Arc<dyn Http>,
    looked_up: VecDeque<LookedUp>,
    slow_busy: bool,
    slow_next: Option<SlowQuery>,
    answers_sender: UnboundedSender<SlowAnswer>,
    answers: UnboundedReceiver<SlowAnswer>,
    shown: bool,
    follower: Follower,
    slow_side: SlowSide,
    results: ShownResults,
    timekeeper: Timekeeper,
}

fn xdg_dir(variable: &str, under_home: &str) -> PathBuf {
    env::var_os(variable)
        .filter(|dir| !dir.is_empty())
        .map_or_else(|| home().join(under_home), PathBuf::from)
}

fn home() -> PathBuf {
    PathBuf::from(env::var_os("HOME").unwrap_or_default())
}

impl Runner {
    async fn new(ctx: Ctx) -> Runner {
        let qalc = ctx.acting().ok().and_then(|()| util::which("qalc"));
        let follower = ctx.hub.follow(&live::TOPICS.map(|(topic, _)| topic));
        let mut collected = collect(&ctx).await;
        let pages = PageSearch::new(collected.zen.take());
        let tabs = OpenTabs::new(zen_tabs::tabs_folder(ctx.opts.profile));
        let (answers_sender, answers) = mpsc::unbounded_channel();
        let timekeeper = Timekeeper::new(ctx.hub.clone(), ctx.opts.dir.clone());
        if ctx.acting().is_ok() {
            let rearming = timekeeper.clone();
            ctx.spawn(async move { rearming.rearm().await });
        }
        Runner {
            timekeeper,
            ctx,
            collected,
            follower,
            slow_side: SlowSide::Settled,
            results: ShownResults::default(),
            tz: TimeZone::system(),
            generation: 0,
            text: String::new(),
            slow_rows: vec![],
            pages,
            tabs,
            slow_at: None,
            qalc,
            qalc_answers: VecDeque::new(),
            http: Arc::from(http::from_env()),
            looked_up: VecDeque::new(),
            slow_busy: false,
            slow_next: None,
            answers_sender,
            answers,
            shown: false,
        }
    }

    async fn run(mut self) -> anyhow::Result<()> {
        let mut shown_rx = self.ctx.shown();
        self.shown = shown_rx.borrow().contains("launcher");
        self.publish(SlowSide::Settled, Selection::Reset);
        loop {
            tokio::select! {
                cmd = self.ctx.cmd() => self.command(cmd),
                () = util::sleep_until(self.slow_at) => {
                    self.slow_at = None;
                    self.ask_slow(SlowQuery { generation: self.generation, text: self.text.clone() });
                }
                Some(answer) = self.answers.recv() => self.got_slow(answer),
                Some(answer) = self.pages.answers.recv() => self.got_pages(answer),
                Some(arrived) = self.tabs.arrived.recv() => self.got_tabs(arrived),
                changed_topics = self.follower.changed_topics() => {
                    if self.shown {
                        self.refresh_things(&changed_topics);
                    }
                }
                changed = shown_rx.changed() => {
                    changed?;
                    let now_shown = shown_rx.borrow().contains("launcher");
                    if now_shown && !self.shown {
                        self.opened().await;
                    }
                    if !now_shown && self.shown {
                        self.pages.close();
                        self.tabs.close();
                    }
                    self.shown = now_shown;
                }
            }
        }
    }

    async fn opened(&mut self) {
        self.collected = collect(&self.ctx).await;
        self.pages.reopen(self.collected.zen.take());
        self.tabs.close();
        self.text.clear();
        self.slow_rows.clear();
        self.publish(SlowSide::Settled, Selection::Reset);
    }

    fn command(&mut self, cmd: Cmd) {
        match cmd.verb.as_str() {
            "launcher.query" => {
                self.query(&cmd.args);
                cmd.reply.ok(json!({}));
            }
            "launcher.activate" => {
                let answer = self.ctx.acting().and_then(|()| self.activate(&cmd.args));
                cmd.reply.send(answer);
            }
            verb if timer_commands::VERBS.contains(&verb) => self.keep_time(cmd),
            zen_tabs::FOCUS_TAB => self.switch_to_tab(cmd),
            "launcher.things" => {
                let rows: Vec<Value> = self.collected.index.things.iter().map(thing_json).collect();
                cmd.reply.ok(json!({"things": rows}));
            }
            other => {
                let message = format!("no command {other}");
                cmd.reply.err(CmdError::unknown(message));
            }
        }
    }

    fn keep_time(&self, cmd: Cmd) {
        if let Err(denied) = self.ctx.acting() {
            cmd.reply.err(denied);
            return;
        }
        let timekeeper = self.timekeeper.clone();
        self.ctx.spawn(async move {
            let answer = timekeeper.answer(&cmd.verb, &cmd.args).await;
            cmd.reply.send(answer);
        });
    }

    fn switch_to_tab(&self, cmd: Cmd) {
        if let Err(denied) = self.ctx.acting() {
            cmd.reply.err(denied);
            return;
        }
        let Some(folder) = self.tabs.folder().map(Path::to_path_buf) else {
            cmd.reply
                .err(CmdError::unavailable("no folder for Zen's sockets".into()));
            return;
        };
        let hub = self.ctx.hub.clone();
        self.ctx.spawn(async move {
            let answer = zen_tabs::switch_to(hub, folder, cmd.args.clone()).await;
            cmd.reply.send(answer);
        });
    }

    fn query(&mut self, args: &Value) {
        self.generation = args
            .get("gen")
            .and_then(Value::as_i64)
            .unwrap_or(self.generation + 1);
        self.text = args
            .get("text")
            .and_then(Value::as_str)
            .unwrap_or("")
            .to_string();
        self.slow_rows.clear();
        let slow_side = if query::wants_slow(&self.text) {
            self.slow_at = Some(Instant::now() + SLOW_AFTER_TYPING_STOPS);
            SlowSide::Pending
        } else {
            self.slow_at = None;
            SlowSide::Settled
        };
        self.pages.ask(&self.ctx, self.generation, &self.text);
        if pages::wanted_for(&self.text) {
            if !self.shown {
                self.tabs.close();
            }
            self.tabs.ask_once(&self.ctx);
        }
        self.publish(slow_side, Selection::Reset);
    }

    fn got_tabs(&mut self, arrived: TabsArrived) {
        self.tabs.take(arrived);
        if pages::wanted_for(&self.text) {
            self.publish(self.slow_side_now(), Selection::KeepUnlessNewFirst);
        }
    }

    fn got_pages(&mut self, answer: PageAnswer) {
        let current = self
            .pages
            .arrived(&self.ctx, answer, self.generation, self.shown);
        if current {
            self.publish(self.slow_side_now(), Selection::KeepUnlessNewFirst);
        }
    }

    fn slow_side_now(&self) -> SlowSide {
        if self.slow_side == SlowSide::Pending || self.slow_at.is_some() {
            SlowSide::Pending
        } else {
            SlowSide::Settled
        }
    }

    fn ask_slow(&mut self, asked: SlowQuery) {
        if self.slow_busy {
            self.slow_next = Some(asked);
            return;
        }
        if lookup::prefixed(&asked.text) {
            self.look_up(asked);
            return;
        }
        let qalc_query = self.qalc_query_for(&asked.text);
        let (Some(qalc), Some(query)) = (self.qalc.clone(), qalc_query) else {
            self.answer_now(asked, None, vec![]);
            return;
        };
        if let Some(known) = self.qalc_answers.iter().find(|known| known.query == query) {
            let qalc = Some(QalcAnswer {
                query,
                line: known.line.clone(),
            });
            self.answer_now(asked, qalc, vec![]);
            return;
        }
        self.slow_busy = true;
        let answers = self.answers_sender.clone();
        self.ctx.spawn(async move {
            let qalc = last_qalc_line(&qalc, &query)
                .await
                .map(|line| QalcAnswer { query, line });
            send_if_listening(
                &answers,
                SlowAnswer {
                    asked,
                    qalc,
                    looked_up: vec![],
                },
            );
        });
    }

    fn answer_now(&self, asked: SlowQuery, qalc: Option<QalcAnswer>, looked_up: Vec<Row>) {
        let answer = SlowAnswer {
            asked,
            qalc,
            looked_up,
        };
        send_if_listening(&self.answers_sender, answer);
    }

    fn look_up(&mut self, asked: SlowQuery) {
        if let Some(known) = self.looked_up.iter().find(|known| known.text == asked.text) {
            let rows = known.rows.clone();
            self.answer_now(asked, None, rows);
            return;
        }
        self.slow_busy = true;
        let answers = self.answers_sender.clone();
        let http = Arc::clone(&self.http);
        let text = asked.text.clone();
        self.ctx.spawn(async move {
            let looked_up = task::spawn_blocking(move || lookup::rows(http.as_ref(), &text))
                .await
                .unwrap_or_default();
            send_if_listening(
                &answers,
                SlowAnswer {
                    asked,
                    qalc: None,
                    looked_up,
                },
            );
        });
    }

    fn qalc_query_for(&self, text: &str) -> Option<String> {
        let wanted = !lookup::prefixed(text) && calc::wants_qalc(text);
        if !wanted || self.qalc.is_none() {
            return None;
        }
        calc::qalc_query(text)
    }

    fn got_slow(
        &mut self,
        SlowAnswer {
            asked,
            qalc,
            looked_up,
        }: SlowAnswer,
    ) {
        self.slow_busy = false;
        let mut found: Vec<Row> = qalc
            .as_ref()
            .and_then(|answer| calc::qalc_answer(&asked.text, &answer.line))
            .map(|answer| vec![query::calc_row(&answer, &asked.text)])
            .unwrap_or_default();
        if let Some(answer) = qalc {
            self.remember(answer);
        }
        if !looked_up.is_empty() {
            self.remember_lookup(&asked.text, &looked_up);
            found = looked_up;
        }
        if let Some(next) = self.slow_next.take()
            && next.generation == self.generation
        {
            self.ask_slow(next);
        }
        if asked.generation != self.generation {
            return;
        }
        let selection = if !found.is_empty() && !lookup::prefixed(&asked.text) {
            Selection::Keep
        } else {
            Selection::Reset
        };
        if !found.is_empty() {
            self.slow_rows = found;
        }
        let slow_side = if self.slow_busy {
            SlowSide::Pending
        } else {
            SlowSide::Settled
        };
        self.publish(slow_side, selection);
    }

    fn remember(&mut self, answer: QalcAnswer) {
        if self
            .qalc_answers
            .iter()
            .any(|known| known.query == answer.query)
        {
            return;
        }
        self.qalc_answers.push_back(answer);
        if self.qalc_answers.len() > QALC_ANSWERS_KEPT {
            self.qalc_answers.pop_front();
        }
    }

    fn remember_lookup(&mut self, text: &str, rows: &[Row]) {
        let failed = rows.iter().any(Row::is_note);
        if failed || self.looked_up.iter().any(|known| known.text == text) {
            return;
        }
        self.looked_up.push_back(LookedUp {
            text: text.to_string(),
            rows: rows.to_vec(),
        });
        if self.looked_up.len() > LOOKUPS_KEPT {
            self.looked_up.pop_front();
        }
    }

    fn publish(&mut self, slow_side: SlowSide, selection: Selection) {
        self.slow_side = slow_side;
        let now = util::now_s();
        let joined = Joined {
            slow: &self.slow_rows,
            pages: self.pages.found(),
            tabs: self.tabs.tabs(),
        };
        let mut rows = query::ranked(&self.text, &self.collected.index, joined, now, &self.tz);
        rows.truncate(query::SHOWN);
        let first_before = self.results.first_id().map(String::from);
        self.results.show(self.generation, rows);
        let keep = match selection {
            Selection::Keep => true,
            Selection::KeepUnlessNewFirst => self.results.first_id() == first_before.as_deref(),
            Selection::Reset => false,
        };
        let pending = slow_side == SlowSide::Pending
            || self.pages.expects(self.generation)
            || (self.tabs.is_asking() && pages::wanted_for(&self.text));
        let state = json!({
            "gen": self.generation,
            "rev": self.results.rev(),
            "pending": pending,
            "keep": keep,
            "armed": self.results.armed(),
            "rows": self.results.wire(),
        });
        self.ctx.state("launcher.results", state);
    }

    fn refresh_things(&mut self, changed_topics: &BTreeSet<String>) {
        let topics = live::Topics::from_hub(&self.ctx.hub);
        let mut stale: Vec<usize> = live::TOPICS
            .iter()
            .filter(|(topic, _)| changed_topics.contains(*topic))
            .map(|(_, source)| *source)
            .collect();
        stale.sort_unstable();
        stale.dedup();
        if stale.is_empty() {
            return;
        }
        let collected = &mut self.collected;
        for source in stale {
            collected.things_by_source[source] = settings::source(source, &topics);
        }
        collected.index.things = all_things(&collected.things_by_source, &collected.timer_things);
        self.publish(self.slow_side_now(), Selection::Keep);
    }

    fn record_use(&self, app_id: String) {
        let file = apps::uses_file(&xdg_dir("XDG_STATE_HOME", ".local/state"));
        self.ctx.spawn(async move {
            let now = util::now_s();
            let recorded =
                task::spawn_blocking(move || apps::record_use(&file, &app_id, now)).await;
            match recorded {
                Ok(Ok(())) => {}
                Ok(Err(error)) => log::warn!("launcher: remembering a use: {error}"),
                Err(error) => log::warn!("launcher: remembering a use: {error}"),
            }
        });
    }

    fn activate(&mut self, args: &Value) -> Result<Value, CmdError> {
        let id = args
            .get("row")
            .and_then(Value::as_str)
            .ok_or_else(|| CmdError::bad_request("row: a row's id".into()))?;
        let shifted = args.get("alt").and_then(Value::as_bool).unwrap_or(false);
        let asked = match args.get("rev").and_then(Value::as_i64) {
            Some(rev) => Asked::Rev(rev),
            None => Asked::Generation(
                args.get("gen")
                    .and_then(Value::as_i64)
                    .unwrap_or(self.generation),
            ),
        };
        let found = self.results.find(&asked, id)?;
        let row = found.row;
        if row.is_note() {
            return Ok(json!({"close": false}));
        }
        let armed_now = found.current && self.results.is_armed(&row.key);
        if !row.confirm.is_empty() && !armed_now {
            if found.current {
                self.results.arm(&row.key);
                self.publish(self.slow_side, Selection::Keep);
            }
            return Ok(json!({"close": false, "armed": true, "title": row.confirm}));
        }
        let act = if shifted && row.alt {
            row.alt_act
        } else {
            row.act
        };
        let Some(act) = act else {
            return Err(CmdError::unavailable(format!(
                "activating {id} isn't built yet"
            )));
        };
        self.results.disarm(&row.key);
        if let Some(app_id) = row.app_used {
            self.record_use(app_id);
        }
        act_runner::run_act(&self.ctx, &act);
        Ok(json!({"close": true, "do": act.wire()}))
    }
}

fn all_things(things_by_source: &[Vec<Thing>], timer_things: &[Thing]) -> Vec<Thing> {
    things_by_source
        .iter()
        .flatten()
        .chain(timer_things)
        .cloned()
        .collect()
}

fn thing_json(thing: &Thing) -> Value {
    json!({
        "title": thing.title,
        "kind": thing.kind,
        "sub": thing.sub,
        "glyph": thing.glyph,
        "key": thing.key,
        "verbs": thing.verbs,
        "stated": thing.stated,
        "weight": thing.weight,
        "level": thing.level,
        "takes_level": thing.takes_level,
        "confirm": thing.confirm,
        "act": thing.act.wire(),
    })
}

async fn last_qalc_line(qalc: &Path, query: &str) -> Option<String> {
    let mut command = Command::new(qalc);
    command
        .arg("-t")
        .arg(query)
        .stdin(Stdio::null())
        .kill_on_drop(true);
    let output = time::timeout(QALC_TIMEOUT, command.output())
        .await
        .ok()?
        .ok()?;
    let printed = String::from_utf8_lossy(&output.stdout).trim().to_string();
    Some(printed.lines().last().unwrap_or("").trim().to_string())
}

async fn collect(ctx: &Ctx) -> Collected {
    let clients = hypr::query("clients").await.unwrap_or(Value::Null);
    let binds = hypr::query("binds").await.unwrap_or(Value::Null);
    let topics = live::Topics::from_hub(&ctx.hub);
    let zen_homes = page_search::zen_homes(ctx.opts.profile);
    let built = task::spawn_blocking(move || {
        let state = xdg_dir("XDG_STATE_HOME", ".local/state");
        let now = util::now_s();
        let tz = TimeZone::system();
        let windows = apps::windows_of(&clients);
        let (apps, games) = load_apps_and_games(&state, &windows);
        let projects = load_projects(&windows);
        let pending = timers::load(&timer_commands::timers_file());
        let things_by_source: Vec<Vec<Thing>> = (0..settings::SOURCES)
            .map(|source| settings::source(source, &topics))
            .collect();
        let timer_things = timers::things(&pending, now, &tz);
        let things = all_things(&things_by_source, &timer_things);
        let index = Index {
            apps,
            games,
            projects,
            things,
            shortcuts: shortcuts::load(&binds),
            pending,
        };
        Collected {
            index,
            things_by_source,
            timer_things,
            zen: Snapshot::locate(&zen_homes, &page_search::copies_folder()),
        }
    });
    built
        .await
        .expect("reading the launcher's sources doesn't panic")
}

fn load_apps_and_games(state: &Path, windows: &[Value]) -> (apps::Apps, steam::Library) {
    let mut entries = desktop::all(
        &desktop::data_dirs(),
        &desktop::languages(),
        &desktop::path_dirs(),
    );
    let games = steam::Library::load(&installed::root(), &entries, windows);
    entries.retain(|entry| !games.replaces(entry));
    let mut apps = apps::Apps::load(
        entries,
        &desktop::current_desktops(),
        apps::Uses::load(&apps::uses_file(state)),
    );
    apps.set_windows(windows);
    (apps, games)
}

fn load_projects(windows: &[Value]) -> projects::Projects {
    let vscode = desktop::find(
        &desktop::VSCODE_DESKTOP_IDS.map(String::from),
        &desktop::data_dirs(),
        &desktop::languages(),
    );
    let home = env::var("HOME").unwrap_or_default();
    let config = xdg_dir("XDG_CONFIG_HOME", ".config");
    projects::Projects::load(
        &config.join("Code/User/workspaceStorage"),
        &home,
        windows,
        vscode.and_then(|app| app.icon),
    )
}
