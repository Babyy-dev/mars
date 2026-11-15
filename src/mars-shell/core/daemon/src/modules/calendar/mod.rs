mod acting;
mod calendars;
mod events;
#[cfg(test)]
mod goldens;
mod ical;
mod rrule;
mod series;
mod view;

use std::collections::BTreeMap;
use std::collections::BTreeSet;
use std::path::Path;
use std::path::PathBuf;
use std::time::Duration;

use jiff::Zoned;
use jiff::civil::Date;
use jiff::tz::TimeZone;
use mars_core_proto::Kind;
use serde_json::Value;
use serde_json::json;
use tokio::sync::mpsc::UnboundedReceiver;
use tokio::sync::mpsc::UnboundedSender;
use tokio::time::Instant;

use crate::mailbox::Cmd;
use crate::mailbox::CmdError;
use crate::module::BoxFuture;
use crate::module::Ctx;
use crate::module::DEFAULT_COMMAND_TIMEOUT;
use crate::module::Module;
use crate::modules::launcher::timers;
use crate::modules::launcher::timers::Pending;
use crate::modules::spawn;
use crate::util::inotify;
use crate::util::inotify::Inotify;
use crate::util::send_if_listening;
use crate::util::sleep_until;
use events::CachedCalendar;
use events::Event;

const MOST_DAYS_IN_A_RANGE: i32 = 62;
const TICK: Duration = Duration::from_secs(1);
const SETTLE: Duration = Duration::from_millis(300);
const RETRY_WATCHES_EVERY: Duration = Duration::from_mins(1);
const REFRESH_EVERY: Duration = Duration::from_mins(10);
const MIDNIGHT_UNKNOWN_RETRY: Duration = Duration::from_hours(1);
const ALL_DAY_SORTS_AT: f64 = 0.0;
const TIMERS_FILE: &str = "timers.json";

pub(super) struct Calendar;

impl Module for Calendar {
    fn id(&self) -> &'static str {
        "calendar"
    }

    fn topics(&self) -> Vec<(String, Kind)> {
        vec![
            ("calendar".into(), Kind::State),
            ("calendar.list".into(), Kind::List),
            ("calendar.events/*".into(), Kind::List),
        ]
    }

    fn timeout(&self, verb: &str) -> Option<Duration> {
        (!matches!(verb, "calendar.add" | "calendar.refresh")).then_some(DEFAULT_COMMAND_TIMEOUT)
    }

    fn run(&self, ctx: Ctx) -> BoxFuture {
        Box::pin(async move { CalendarTask::new(ctx)?.run().await })
    }
}

fn home() -> PathBuf {
    PathBuf::from(std::env::var_os("HOME").unwrap_or_default())
}

fn config_path() -> PathBuf {
    std::env::var_os("XDG_CONFIG_HOME")
        .filter(|value| !value.is_empty())
        .map_or_else(|| home().join(".config"), PathBuf::from)
        .join("mars/calendars")
}

fn cache_dir() -> PathBuf {
    crate::options::user_dir("XDG_CACHE_HOME")
        .filter(|value| !value.is_empty())
        .map_or_else(|| home().join(".cache"), PathBuf::from)
        .join("mars/calendars")
}

fn timers_path() -> PathBuf {
    std::env::var_os("XDG_STATE_HOME")
        .filter(|value| !value.is_empty())
        .map_or_else(|| home().join(".local/state"), PathBuf::from)
        .join("mars")
        .join(TIMERS_FILE)
}

fn milliseconds(moment: &Zoned) -> i64 {
    moment.timestamp().as_millisecond()
}

fn local_now(here: &TimeZone) -> Zoned {
    jiff::Timestamp::now().to_zoned(here.clone())
}

struct Gathered {
    list: Vec<Value>,
    days: BTreeMap<Date, Vec<Event>>,
}

fn read_calendars(today: Date, here: &TimeZone) -> Gathered {
    let configured =
        calendars::configured(&std::fs::read_to_string(config_path()).unwrap_or_default());
    let dir = cache_dir();
    let cached: Vec<CachedCalendar> = configured
        .iter()
        .map(|calendar| CachedCalendar {
            text: std::fs::read(dir.join(calendars::cache_name(&calendar.url)))
                .ok()
                .map(|bytes| String::from_utf8_lossy(&bytes).into_owned()),
            color: calendar.color.clone(),
        })
        .collect();
    let list = configured
        .iter()
        .map(|calendar| {
            json!({"id": calendars::cache_name(&calendar.url).trim_end_matches(".ics"),
                   "name": calendar.name, "color": calendar.color, "where": calendar.place()})
        })
        .collect();
    Gathered {
        list,
        days: events::gather(&cached, today, here),
    }
}

fn event_row(event: &Event, day: Date, now: &Zoned) -> Value {
    json!({
        "id": format!("{day}|{}", event.key()), "day": day.to_string(), "kind": "event",
        "key": event.key(), "title": event.title,
        "start": milliseconds(&event.start), "end": milliseconds(&event.end),
        "all_day": event.all_day, "color": event.color,
        "link": if event.link.is_empty() { Value::Null } else { Value::from(event.link.clone()) },
        "sub": view::sub(event, day, now), "past": view::past(event, now),
        "join": view::join(event, now).as_str(),
    })
}

#[expect(
    clippy::cast_possible_truncation,
    reason = "rounded to whole milliseconds first, and any clock time in milliseconds fits an i64"
)]
fn timer_row(timer: &Pending, day: Date, now: &Zoned, here: &TimeZone) -> Value {
    let now_seconds = now.timestamp().as_microsecond() as f64 / 1e6;
    let kind = if timer.kind == "timer" {
        "timer"
    } else {
        "reminder"
    };
    json!({"id": format!("{day}|{}", timer.id), "day": day.to_string(), "kind": kind,
           "key": timer.id, "title": timers::title(timer), "glyph": timers::glyph(&timer.kind),
           "due": (timer.due * 1000.0).round() as i64,
           "sub": view::timer_sub(timer.due, now_seconds, here)})
}

fn agenda(
    day: Date,
    events: &[Event],
    pending: &[Pending],
    now: &Zoned,
    here: &TimeZone,
) -> Vec<Value> {
    let mut rows: Vec<(f64, Value)> = events
        .iter()
        .map(|event| {
            let sorts_at = if event.all_day {
                ALL_DAY_SORTS_AT
            } else {
                event.start.timestamp().as_second() as f64
            };
            (sorts_at, event_row(event, day, now))
        })
        .collect();
    for timer in pending {
        let due_day =
            view::instant_of_seconds(timer.due).map(|due| due.to_zoned(here.clone()).date());
        if due_day == Some(day) {
            rows.push((timer.due, timer_row(timer, day, now, here)));
        }
    }
    rows.sort_by(|a, b| a.0.total_cmp(&b.0));
    rows.into_iter().map(|(_, row)| row).collect()
}

fn days_of_topic(topic: &str) -> Option<(Date, Date)> {
    let (_, args) = mars_core_proto::topic::split(topic)?;
    let from: Date = args.first()?.parse().ok()?;
    let to: Date = args.get(1)?.parse().ok()?;
    let last_allowed = from
        .checked_add(jiff::Span::new().days(MOST_DAYS_IN_A_RANGE - 1))
        .ok()?;
    let to = to.min(last_allowed);
    (from <= to).then_some((from, to))
}

fn days_from(from: Date, to: Date) -> impl Iterator<Item = Date> {
    std::iter::successors(Some(from), |day| day.tomorrow().ok()).take_while(move |day| *day <= to)
}

struct View {
    today: Date,
    loading: bool,
    gathered: Gathered,
    open: BTreeSet<String>,
}

impl View {
    fn events_on(&self, day: Date) -> &[Event] {
        self.gathered.days.get(&day).map_or(&[], Vec::as_slice)
    }

    fn meeting_link(&self, row_id: &str) -> Result<&str, CmdError> {
        let missing = || CmdError::not_found(format!("no event {row_id}"));
        let (day, key) = row_id.split_once('|').ok_or_else(missing)?;
        let day: Date = day.parse().map_err(|_| missing())?;
        let event = self
            .events_on(day)
            .iter()
            .find(|event| event.key() == key)
            .ok_or_else(missing)?;
        if event.link.is_empty() {
            return Err(CmdError::bad_request(format!(
                "{row_id} has no meeting link"
            )));
        }
        Ok(&event.link)
    }

    fn publish(&self, ctx: &Ctx, here: &TimeZone) {
        let now = local_now(here);
        let tomorrow = self
            .today
            .tomorrow()
            .map_or(&[][..], |day| self.events_on(day));
        let next = view::next(self.events_on(self.today), tomorrow, self.today, &now).map(
            |(event, text)| {
                let mut row = event_row(event, event.start.date(), &now);
                row["sub"] = text.into();
                row
            },
        );
        let hero = view::hero(self.today);
        ctx.state(
            "calendar",
            json!({"loading": self.loading, "today": self.today.to_string(),
                   "calendars": self.gathered.list.len(),
                   "hero": {"day": hero.day, "weekday": hero.weekday, "week": hero.month_and_week},
                   "next": next, "title": view::day_title(self.today, self.today)}),
        );
        ctx.list("calendar.list", self.gathered.list.clone());
        let pending = timers::load(&timers_path());
        for topic in &self.open {
            let rows = days_of_topic(topic).map_or_else(Vec::new, |(from, to)| {
                days_from(from, to)
                    .flat_map(|day| agenda(day, self.events_on(day), &pending, &now, here))
                    .collect()
            });
            ctx.list(topic, rows);
        }
    }
}

fn next_midnight(here: &TimeZone) -> Instant {
    let now = local_now(here);
    let midnight = now.date().tomorrow().ok().and_then(|day| {
        here.to_ambiguous_zoned(day.to_datetime(jiff::civil::Time::midnight()))
            .compatible()
            .ok()
    });
    let wait = midnight.map_or(MIDNIGHT_UNKNOWN_RETRY, |midnight| {
        let seconds = midnight.timestamp().as_second() - now.timestamp().as_second();
        Duration::from_secs(u64::try_from(seconds).unwrap_or(0).max(1))
    });
    Instant::now() + wait
}

fn watch_dir(inotify: &Inotify, dir: &Path) -> Option<i32> {
    inotify.add(dir, inotify::dir_changes()).ok()
}

fn watch_parent(inotify: &Inotify, path: &Path) -> Option<i32> {
    watch_dir(inotify, path.parent()?)
}

#[derive(Clone, Copy)]
enum Change {
    Calendars,
    Timers,
}

struct Watches {
    config: Option<i32>,
    cache: Option<i32>,
    timers: Option<i32>,
}

impl Watches {
    fn new(inotify: &Inotify) -> Watches {
        Watches {
            config: watch_parent(inotify, &config_path()),
            cache: watch_dir(inotify, &cache_dir()),
            timers: watch_parent(inotify, &timers_path()),
        }
    }

    fn any_missing(&self) -> bool {
        self.config.is_none() || self.cache.is_none() || self.timers.is_none()
    }

    fn add_missing(&mut self, inotify: &Inotify) -> Option<Change> {
        if self.config.is_none() {
            self.config = watch_parent(inotify, &config_path());
        }
        if self.timers.is_none() {
            self.timers = watch_parent(inotify, &timers_path());
        }
        if self.cache.is_some() {
            return None;
        }
        self.cache = watch_dir(inotify, &cache_dir());
        self.cache.map(|_| Change::Calendars)
    }

    fn change(&self, changed: &[inotify::Event]) -> Option<Change> {
        let watched = |watch: Option<i32>, event: &inotify::Event| Some(event.wd) == watch;
        if changed
            .iter()
            .any(|event| watched(self.config, event) || watched(self.cache, event))
        {
            return Some(Change::Calendars);
        }
        changed
            .iter()
            .any(|event| watched(self.timers, event) && event.name.as_deref() == Some(TIMERS_FILE))
            .then_some(Change::Timers)
    }
}

struct CalendarTask {
    ctx: Ctx,
    here: TimeZone,
    view: View,
    inotify: Inotify,
    watches: Watches,
    gathered_tx: UnboundedSender<Gathered>,
    gathered_rx: UnboundedReceiver<Gathered>,
    shown: bool,
    settle_at: Option<Instant>,
    tick_at: Option<Instant>,
    refreshed_at: Option<Instant>,
    midnight_at: Instant,
    retry_watches_at: Instant,
}

impl CalendarTask {
    fn new(ctx: Ctx) -> anyhow::Result<CalendarTask> {
        let here = TimeZone::system();
        let view = View {
            today: local_now(&TimeZone::system()).date(),
            loading: true,
            gathered: Gathered {
                list: Vec::new(),
                days: BTreeMap::new(),
            },
            open: BTreeSet::new(),
        };
        view.publish(&ctx, &here);
        let inotify = Inotify::new()?;
        let (gathered_tx, gathered_rx) = tokio::sync::mpsc::unbounded_channel();
        Ok(CalendarTask {
            view,
            watches: Watches::new(&inotify),
            inotify,
            gathered_tx,
            gathered_rx,
            shown: false,
            settle_at: None,
            tick_at: None,
            refreshed_at: None,
            midnight_at: next_midnight(&here),
            retry_watches_at: Instant::now() + RETRY_WATCHES_EVERY,
            here,
            ctx,
        })
    }

    fn publish(&self) {
        self.view.publish(&self.ctx, &self.here);
    }

    fn start_gather(&self) {
        let gathered_tx = self.gathered_tx.clone();
        let here = self.here.clone();
        let today = self.view.today;
        tokio::task::spawn_blocking(move || {
            send_if_listening(&gathered_tx, read_calendars(today, &here));
        });
    }

    fn refresh_if_due(&mut self) {
        let due = self
            .refreshed_at
            .is_none_or(|at| at.elapsed() >= REFRESH_EVERY);
        if self.shown && due && self.ctx.acting().is_ok() {
            self.refreshed_at = Some(Instant::now());
            tokio::task::spawn_blocking(|| acting::refresh().ok());
        }
    }

    fn next_tick(&self) -> Option<Instant> {
        self.shown.then(|| Instant::now() + TICK)
    }

    async fn run(mut self) -> anyhow::Result<()> {
        self.start_gather();
        let mut shown_rx = self.ctx.shown();
        self.shown = shown_rx.borrow().contains("calendar");
        self.tick_at = self.next_tick();
        loop {
            tokio::select! {
                Some(gathered) = self.gathered_rx.recv() => {
                    self.view.gathered = gathered;
                    self.view.loading = false;
                    self.publish();
                }
                changed = self.inotify.events() => {
                    let change = self.watches.change(&changed?);
                    self.apply(change);
                }
                () = sleep_until(self.settle_at) => {
                    self.settle_at = None;
                    self.start_gather();
                }
                () = sleep_until(self.tick_at) => {
                    self.tick_at = self.next_tick();
                    self.refresh_if_due();
                    self.publish();
                }
                () = tokio::time::sleep_until(self.midnight_at) => {
                    self.midnight_at = next_midnight(&self.here);
                    self.view.today = local_now(&TimeZone::system()).date();
                    self.start_gather();
                }
                () = tokio::time::sleep_until(self.retry_watches_at), if self.watches.any_missing() => {
                    self.retry_watches_at = Instant::now() + RETRY_WATCHES_EVERY;
                    if let Some(Change::Calendars) = self.watches.add_missing(&self.inotify) {
                        self.start_gather();
                    }
                }
                changed = shown_rx.changed() => {
                    changed?;
                    let shown = shown_rx.borrow().contains("calendar");
                    if shown != self.shown {
                        self.shown = shown;
                        self.tick_at = self.shown.then(Instant::now);
                    }
                }
                cmd = self.ctx.cmd() => self.command(cmd),
            }
        }
    }

    fn apply(&mut self, change: Option<Change>) {
        match change {
            Some(Change::Calendars) => self.settle_at = Some(Instant::now() + SETTLE),
            Some(Change::Timers) => self.publish(),
            None => {}
        }
    }

    fn command(&mut self, cmd: Cmd) {
        let topic = cmd
            .args
            .get("topic")
            .and_then(Value::as_str)
            .unwrap_or_default()
            .to_string();
        match cmd.verb.as_str() {
            "topic.open" => {
                self.view.open.insert(topic);
                self.publish();
            }
            "topic.close" => {
                self.view.open.remove(&topic);
            }
            "calendar.add" | "calendar.remove" | "calendar.join" => match self.ctx.acting() {
                Ok(()) => self.act(cmd),
                Err(refused) => cmd.reply.err(refused),
            },
            "calendar.refresh" => match self.ctx.acting() {
                Ok(()) => {
                    self.refreshed_at = Some(Instant::now());
                    refreshing(cmd);
                }
                Err(refused) => cmd.reply.err(refused),
            },
            other => {
                let unknown = format!("no command {other}");
                cmd.reply.err(CmdError::unknown(unknown));
            }
        }
    }

    fn act(&self, cmd: Cmd) {
        let text = |key: &str| {
            cmd.args
                .get(key)
                .and_then(Value::as_str)
                .unwrap_or_default()
        };
        match cmd.verb.as_str() {
            "calendar.add" => match calendars::link(text("url")) {
                Some(url) => adding(url, cmd),
                None => cmd
                    .reply
                    .err(CmdError::bad_request("url: a calendar link".into())),
            },
            "calendar.remove" => removing(text("id").to_string(), cmd),
            "calendar.join" => {
                let answer = self.view.meeting_link(text("id")).and_then(|link| {
                    spawn::open_as_app(link)?;
                    Ok(json!({}))
                });
                cmd.reply.send(answer);
            }
            other => {
                let unknown = format!("no command {other}");
                cmd.reply.err(CmdError::unknown(unknown));
            }
        }
    }
}

fn adding(url: String, cmd: Cmd) {
    tokio::task::spawn_blocking(move || {
        let answer = acting::add(&url)
            .map(|()| json!({}))
            .map_err(|refused| CmdError::new("failed", refused.to_string()));
        cmd.reply.send(answer);
    });
}

fn removing(id: String, cmd: Cmd) {
    tokio::task::spawn_blocking(move || {
        let answer = match acting::remove(&id) {
            Ok(true) => Ok(json!({})),
            Ok(false) => Err(CmdError::not_found(format!("no calendar {id}"))),
            Err(error) => Err(CmdError::new("failed", format!("removing it: {error}"))),
        };
        cmd.reply.send(answer);
    });
}

fn refreshing(cmd: Cmd) {
    tokio::task::spawn_blocking(move || {
        let answer = acting::refresh()
            .map(|()| json!({}))
            .map_err(|refused| CmdError::new("failed", refused.to_string()));
        cmd.reply.send(answer);
    });
}
