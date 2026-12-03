mod act;
mod error;
#[cfg(test)]
mod goldens;
mod import;
mod importing;
mod keeper;
mod keeping;
mod lookups;
pub(super) mod model;
mod one_change;
mod root_helper;
mod route_events;
mod state_file;
mod tunnel;
mod warp;
mod work_dir;

use std::future;
use std::path::Path;
use std::time::Duration;

use mars_core_proto::Kind;
use rustix::fs::inotify::WatchFlags;
use serde_json::{Map, Value, json};
use tokio::sync::{mpsc, watch};
use tokio::task;
use tokio::time::Instant;

use crate::hub::{Hub, Shown};
use crate::mailbox::Cmd;
use crate::module::{BoxFuture, Ctx, DEFAULT_COMMAND_TIMEOUT, Module};
use crate::util::inotify::{self, Event, Inotify};
use crate::util::uevent::Uevents;
use crate::util::{now_s, sleep_until};

use act::Activity;
use importing::import_chosen;
use keeping::{Keeping, Wake};
use model::{Files, Paths, Profile, Status};
use one_change::OneChange;

const SETTLE: Duration = Duration::from_millis(40);
const UEVENT_SETTLE: Duration = Duration::from_millis(100);
const QUIET_TUNNEL_LOOK: Duration = Duration::from_secs(3);
const PANEL_CLOCK_TICK: Duration = Duration::from_secs(1);
const SILENT_EDGE_MARGIN: Duration = Duration::from_millis(50);
const REWATCH: Duration = Duration::from_secs(30);

const STATE_FILES: [&str; 2] = ["vpn.json", "vpn-places.json"];
const QUICK_VERBS: [&str; 5] = [
    "vpn.status",
    "vpn.auto",
    "vpn.auto_place",
    "vpn.trust",
    "vpn.untrust",
];

pub(super) struct Vpn;

impl Module for Vpn {
    fn id(&self) -> &'static str {
        "vpn"
    }

    fn topics(&self) -> Vec<(String, Kind)> {
        vec![
            ("vpn".into(), Kind::State),
            ("vpn.places".into(), Kind::List),
            ("vpn.servers".into(), Kind::List),
        ]
    }

    fn timeout(&self, verb: &str) -> Option<Duration> {
        QUICK_VERBS
            .contains(&verb)
            .then_some(DEFAULT_COMMAND_TIMEOUT)
    }

    fn run(&self, ctx: Ctx) -> BoxFuture {
        Box::pin(async move { run(ctx).await })
    }
}

struct Watches {
    inotify: Inotify,
    state_dir: Option<i32>,
    index_dir: Option<i32>,
    run_dir: Option<i32>,
    killswitch_dir: Option<i32>,
}

impl Watches {
    fn new(paths: &Paths) -> anyhow::Result<Watches> {
        let mut watches = Watches {
            inotify: Inotify::new()?,
            state_dir: None,
            index_dir: None,
            run_dir: None,
            killswitch_dir: None,
        };
        watches.add_missing(paths);
        Ok(watches)
    }

    fn add_missing(&mut self, paths: &Paths) {
        let inotify = &self.inotify;
        let add = |dir: Option<&Path>, mask: WatchFlags| inotify.add(dir?, mask).ok();
        let killswitch_dir = paths.ks_mark.parent();
        if self.state_dir.is_none() {
            self.state_dir = add(Some(&paths.state_dir), inotify::dir_changes());
        }
        if self.index_dir.is_none() {
            self.index_dir = add(paths.index.parent(), inotify::dir_changes());
        }
        if self.run_dir.is_none() {
            let comes_or_goes = WatchFlags::CREATE
                | WatchFlags::DELETE
                | WatchFlags::MOVED_TO
                | WatchFlags::MOVED_FROM;
            self.run_dir = add(killswitch_dir.and_then(Path::parent), comes_or_goes);
        }
        if self.killswitch_dir.is_none() {
            self.killswitch_dir = add(
                killswitch_dir,
                inotify::dir_changes() | WatchFlags::DELETE_SELF,
            );
        }
    }

    fn any_missing(&self) -> bool {
        self.state_dir.is_none() || self.index_dir.is_none() || self.killswitch_dir.is_none()
    }

    fn next_rewatch(&self) -> Option<Instant> {
        self.any_missing().then(|| Instant::now() + REWATCH)
    }

    fn rewatch(&mut self, paths: &Paths) -> Option<Instant> {
        self.add_missing(paths);
        self.next_rewatch()
    }

    fn touch_read_files(&mut self, events: &[Event], paths: &Paths) -> bool {
        let file_name = |path: Option<&Path>| {
            path.and_then(Path::file_name)
                .map(|name| name.to_string_lossy().into_owned())
        };
        let index_name = file_name(Some(&paths.index));
        let killswitch_dir_name = file_name(paths.ks_mark.parent());
        let mut touched = false;
        for event in events {
            let name = event.name_text();
            if Some(event.wd) == self.state_dir {
                touched |= name.is_some_and(|n| STATE_FILES.contains(&n));
            } else if Some(event.wd) == self.index_dir {
                touched |= name == index_name.as_deref();
            } else if Some(event.wd) == self.run_dir {
                if name == killswitch_dir_name.as_deref() {
                    if let Some(wd) = self.killswitch_dir.take() {
                        self.inotify.remove(wd);
                    }
                    touched = true;
                }
            } else if Some(event.wd) == self.killswitch_dir {
                touched = true;
            }
        }
        if touched {
            self.add_missing(paths);
        }
        touched
    }
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum SubPages {
    Listed,
    Empty,
}

impl SubPages {
    fn wanted_by(shown: &Shown) -> SubPages {
        if shown.contains("vpn") || shown.contains("launcher") {
            SubPages::Listed
        } else {
            SubPages::Empty
        }
    }
}

struct View {
    files: Files,
    now: f64,
}

impl View {
    async fn read(paths: &Paths) -> View {
        let paths = paths.clone();
        let files = task::spawn_blocking(move || model::read(&paths))
            .await
            .unwrap_or_default();
        View {
            files,
            now: now_s(),
        }
    }

    fn next_tick(&self, panel_shown: bool) -> Option<Instant> {
        let now = Instant::now();
        let quiet_tunnel = self.files.tunnel().is_some_and(|t| t.rx_packets == 0);
        let silent_edge = self.files.silent_edge(now_s()).map(|edge| {
            now + Duration::from_secs_f64((edge - now_s()).max(0.0)) + SILENT_EDGE_MARGIN
        });
        [
            panel_shown.then(|| now + PANEL_CLOCK_TICK),
            quiet_tunnel.then(|| now + QUIET_TUNNEL_LOOK),
            silent_edge,
        ]
        .into_iter()
        .flatten()
        .min()
    }
}

fn connected_ssid(hub: &Hub) -> Option<String> {
    let wifi = hub.get("wifi.bar")?;
    if wifi.get("kind").and_then(Value::as_str) != Some("connected") {
        return None;
    }
    let name = wifi.get("name").and_then(Value::as_str)?;
    (!name.is_empty()).then(|| name.to_string())
}

fn exit_json(exit: Option<&Map<String, Value>>, now: f64) -> Value {
    let Some(exit) = exit else {
        return Value::Null;
    };
    json!({
        "ip": exit.get("ip"), "city": exit.get("city"), "country": exit.get("country"),
        "cc": exit.get("cc"), "org": exit.get("org"), "at": exit.get("at"),
        "fresh": model::exit_is_fresh(exit, now),
    })
}

fn main_page(
    ctx: &Ctx,
    view: &View,
    profiles: &[Profile],
    status: &Status,
    activity: &Activity,
) -> Value {
    let files = &view.files;
    let bar = model::bar(files, profiles, status);
    let exit = model::cached_exit(files, status.tunnel_up());
    let mut page = model::panel(files, profiles, status, view.now, exit);
    let ssid = connected_ssid(&ctx.hub);
    let trusted = model::trusted(files);
    let target = files.target(profiles);
    let fields = page.as_object_mut().expect("model::panel builds an object");
    fields.insert("ready".into(), true.into());
    fields.insert("kind".into(), status.kind.as_str().into());
    fields.insert("name".into(), status.name.clone().into());
    fields.insert("cli".into(), model::cli(profiles, status).into());
    fields.insert(
        "bar".into(),
        json!({"glyph": bar["text"], "class": bar["class"], "alt": bar["alt"], "tooltip": bar["tooltip"]}),
    );
    fields.insert("exit".into(), exit_json(exit, view.now));
    fields.insert(
        "trust_offer".into(),
        ssid.clone().filter(|s| !trusted.contains(s)).into(),
    );
    fields.insert("trusted".into(), trusted.into());
    fields.insert("ssid".into(), ssid.into());
    fields.insert("servers".into(), profiles.len().into());
    fields.insert(
        "target_title".into(),
        target
            .as_deref()
            .and_then(|t| model::key_title(profiles, Some(t)))
            .into(),
    );
    fields.insert("target".into(), target.into());
    fields.insert("helper_missing".into(), (!files.helper).into());
    fields.extend(model::auto_connect(files, profiles));
    fields.insert("lan".into(), files.lan_in_effect.into());
    fields.insert("warp".into(), model::warp(profiles, status));
    if let Value::Object(acting) = activity.fields(Instant::now()) {
        fields.extend(acting);
    }
    page
}

fn publish(ctx: &Ctx, view: &View, sub_pages: SubPages, activity: &Activity) {
    let profiles = view.files.profiles();
    let status = view.files.status(view.now);
    let page = main_page(ctx, view, &profiles, &status, activity);
    let here = page.get("here").and_then(Value::as_str).map(String::from);
    ctx.state("vpn", page);
    match sub_pages {
        SubPages::Listed => {
            let groups = model::locations(&profiles);
            ctx.list(
                "vpn.places",
                model::place_rows(&profiles, &groups, here.as_deref()),
            );
            ctx.list("vpn.servers", model::server_rows(&groups));
        }
        SubPages::Empty => {
            ctx.list("vpn.places", Vec::new());
            ctx.list("vpn.servers", Vec::new());
        }
    }
}

async fn answer(ctx: &Ctx, paths: &Paths, view: &View, activity: &mut Activity, cmd: Cmd) {
    match cmd.verb.as_str() {
        "vpn.status" => {
            let files = View::read(paths).await.files;
            let profiles = files.profiles();
            let status = files.status(now_s());
            let text = model::cli(&profiles, &status);
            cmd.reply
                .ok(json!({"kind": status.kind.as_str(), "text": text}));
        }
        "vpn.import" => match ctx.acting() {
            Ok(()) => import_chosen(ctx, paths, cmd),
            Err(refused) => cmd.reply.err(refused),
        },
        _ => activity.start(ctx, paths, &view.files, cmd),
    }
}

fn open_uevents() -> Option<Uevents> {
    Uevents::open()
        .inspect_err(|e| {
            log::warn!("vpn: no uevents ({e}); interfaces are seen only with the files' changes");
        })
        .ok()
}

async fn keeper_wake(keeping: Option<&mut Keeping>) -> anyhow::Result<Wake> {
    match keeping {
        Some(keeping) => keeping.next().await,
        None => future::pending().await,
    }
}

fn keep(keeping: Option<&mut Keeping>, wake: Wake) {
    if let Some(keeping) = keeping {
        keeping.handle(wake);
    }
}

async fn net_uevent(uevents: Option<&Uevents>) -> std::io::Result<()> {
    match uevents {
        Some(u) => u.event(b"SUBSYSTEM=net", UEVENT_SETTLE).await,
        None => future::pending().await,
    }
}

fn next_look(
    reread_at: Option<Instant>,
    view: &View,
    panel_shown: bool,
    activity: &Activity,
) -> Option<Instant> {
    [
        reread_at,
        view.next_tick(panel_shown),
        activity.error_ends(),
    ]
    .into_iter()
    .flatten()
    .min()
}

fn shown_now(shown_rx: &watch::Receiver<Shown>) -> (bool, SubPages) {
    let shown = shown_rx.borrow();
    (shown.contains("vpn"), SubPages::wanted_by(&shown))
}

async fn run(ctx: Ctx) -> anyhow::Result<()> {
    let paths = Paths::from_env();
    let mut watches = Watches::new(&paths)?;
    let uevents = open_uevents();
    let mut shown_rx = ctx.shown();
    let (mut panel_shown, mut sub_pages) = shown_now(&shown_rx);
    let (finished_tx, mut finished) = mpsc::unbounded_channel();
    let one_change = OneChange::default();
    let mut activity = Activity::new(finished_tx, one_change.clone());
    let mut view = View::read(&paths).await;
    publish(&ctx, &view, sub_pages, &activity);
    let mut keeping = Keeping::if_acting(&ctx, &paths, one_change);
    let mut reread_at: Option<Instant> = None;
    let mut rewatch_at = watches.next_rewatch();
    loop {
        let look_at = next_look(reread_at, &view, panel_shown, &activity);
        tokio::select! {
            events = watches.inotify.events() => {
                if watches.touch_read_files(&events?, &paths) {
                    reread_at.get_or_insert(Instant::now() + SETTLE);
                }
            }
            uevent = net_uevent(uevents.as_ref()) => {
                uevent?;
                reread_at.get_or_insert(Instant::now() + SETTLE);
            }
            () = sleep_until(look_at) => {
                reread_at = None;
                activity.forget_old_error(Instant::now());
                view = View::read(&paths).await;
                publish(&ctx, &view, sub_pages, &activity);
            }
            () = sleep_until(rewatch_at) => {
                rewatch_at = watches.rewatch(&paths);
                reread_at.get_or_insert(Instant::now());
            }
            changed = shown_rx.changed() => {
                changed?;
                let now = shown_now(&shown_rx);
                if now != (panel_shown, sub_pages) {
                    (panel_shown, sub_pages) = now;
                    reread_at = Some(Instant::now());
                }
            }
            cmd = ctx.cmd() => {
                answer(&ctx, &paths, &view, &mut activity, cmd).await;
                publish(&ctx, &view, sub_pages, &activity);
            }
            wake = keeper_wake(keeping.as_mut()) => keep(keeping.as_mut(), wake?),
            Some(done) = finished.recv() => {
                keep(keeping.as_mut(), Wake::Asked);
                let (reply, answer) = activity.finished(&ctx, done);
                view = View::read(&paths).await;
                publish(&ctx, &view, sub_pages, &activity);
                reply.send(answer);
            }
        }
    }
}
