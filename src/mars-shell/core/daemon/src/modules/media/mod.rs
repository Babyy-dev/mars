mod acting;
mod child;
mod cover;
#[cfg(test)]
mod cut_clock_tests;
#[cfg(test)]
mod goldens;
mod hidden;
mod lyrics;
pub(crate) mod mpris;
mod players;
mod prefs;
mod shelf;
#[cfg(test)]
mod shelf_tests;
mod sponsor;
mod streams;
mod text;
pub(super) mod unicode;
mod view;
mod wave;

use std::collections::{BTreeSet, HashMap};
use std::env;
use std::path::PathBuf;
use std::sync::Arc;
use std::time::Duration;

use mars_core_proto::Kind;
use serde_json::{Value, json};
use tokio::sync::mpsc;
use tokio::time::Instant;

use crate::module::{BoxFuture, Ctx, Module};
use crate::options::Profile;
use crate::util::http;
use crate::util::inotify::{self, Inotify};
use crate::util::{mono, now_s, sleep_until};
use cover::{Covers, Wanted};
use hidden::{Endpoint, EndpointPids, HiddenSource};
use lyrics::FoundLyrics;
use mpris::Event;
use players::{Arrival, Files, Player, Players, Reading, Status, Track};
use prefs::Prefs;
use streams::Streams;
use view::LyricsState;
use wave::Wave;

const TICK: Duration = Duration::from_secs(1);
const PREFETCH_AFTER: Duration = Duration::from_secs(2);
const POSITION_DRIFT_SECS: f64 = 0.3;
const CHOICE_FILE_NAME: &str = "mars-media-player";
const OFFSET_FILE_NAME: &str = "mars-media-offset.json";
const WAVE_TOPIC: &str = "media.wave";

pub(super) struct Media;

impl Module for Media {
    fn id(&self) -> &'static str {
        "media"
    }

    fn topics(&self) -> Vec<(String, Kind)> {
        vec![
            ("media.now".into(), Kind::State),
            ("media.players".into(), Kind::List),
            ("media.lyrics".into(), Kind::State),
            (WAVE_TOPIC.into(), Kind::Stream),
        ]
    }

    fn run(&self, ctx: Ctx) -> BoxFuture {
        Box::pin(async move { Watcher::start(ctx).await?.run().await })
    }
}

fn xdg_dir(variable: &str, under_home: &str) -> PathBuf {
    env::var_os(variable).filter(|v| !v.is_empty()).map_or_else(
        || PathBuf::from(env::var_os("HOME").unwrap_or_default()).join(under_home),
        PathBuf::from,
    )
}

fn cache_dir() -> PathBuf {
    xdg_dir("XDG_CACHE_HOME", ".cache").join("mars-media")
}

fn prefs_file() -> PathBuf {
    xdg_dir("XDG_STATE_HOME", ".local/state").join("mars/media.json")
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
struct Surfaces {
    panel: bool,
    lock: bool,
}

impl Surfaces {
    fn of(shown: &BTreeSet<String>) -> Surfaces {
        Surfaces {
            panel: shown.contains("media"),
            lock: shown.contains("lock"),
        }
    }

    fn following(self) -> bool {
        self.panel || self.lock
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Rate {
    Paused,
    Playing,
}

impl Rate {
    fn of(status: Status) -> Rate {
        if status == Status::Playing {
            Rate::Playing
        } else {
            Rate::Paused
        }
    }

    fn per_second(self) -> f64 {
        match self {
            Rate::Paused => 0.0,
            Rate::Playing => 1.0,
        }
    }
}

struct SentPosition {
    player: String,
    track: String,
    position: Option<f64>,
    at: f64,
    rate: Rate,
}

impl SentPosition {
    fn still_holds_for(&self, fresh: &SentPosition) -> bool {
        if self.player != fresh.player || self.track != fresh.track || self.rate != fresh.rate {
            return false;
        }
        match (self.position, fresh.position) {
            (Some(sent), Some(position)) => {
                let expected = sent + (fresh.at - self.at) * self.rate.per_second();
                (position - expected).abs() <= POSITION_DRIFT_SECS
            }
            (None, None) => true,
            _ => false,
        }
    }
}

#[derive(Default)]
struct LyricsLookup {
    key: String,
    found: Option<FoundLyrics>,
    job: u64,
    offset: f64,
    caption_seq: u64,
}

struct Prefetch {
    key: String,
    at: Instant,
}

struct LyricsAnswer {
    job: u64,
    found: FoundLyrics,
    saved_shift: Option<f64>,
}

struct Watcher {
    ctx: Ctx,
    conn: zbus::Connection,
    players: Players,
    events: mpsc::UnboundedReceiver<Event>,
    identities: HashMap<String, String>,
    runtime: PathBuf,
    cache: PathBuf,
    http: Arc<dyn http::Http>,
    sent: Option<SentPosition>,
    surfaces: Surfaces,
    lyrics: LyricsLookup,
    prefetch: Option<Prefetch>,
    answers_tx: mpsc::UnboundedSender<LyricsAnswer>,
    answers_rx: mpsc::UnboundedReceiver<LyricsAnswer>,
    last_skip: Option<Instant>,
    wave: Wave,
    streams: Streams,
    pids: EndpointPids,
    peek: Option<String>,
    covers: Covers,
    prefs: Prefs,
}

impl Watcher {
    async fn start(ctx: Ctx) -> anyhow::Result<Watcher> {
        let runtime = if ctx.opts.profile == Profile::Live {
            mars_core_proto::paths::runtime_dir()
        } else {
            ctx.opts.dir.clone()
        };
        let conn = zbus::Connection::session().await?;
        let (found, events) = mpris::watch(conn.clone()).await?;
        let mut players = Players::new(Files::in_dir(&runtime));
        players.start(found, mono());
        let (answers_tx, answers_rx) = mpsc::unbounded_channel();
        let cache = cache_dir();
        let covers = Covers::new(cache.clone(), ctx.opts.profile);
        let prefs = Prefs::load(&ctx.hub, prefs_file()).await;
        Ok(Watcher {
            ctx,
            conn,
            players,
            events,
            identities: HashMap::new(),
            runtime,
            cache,
            http: Arc::from(http::from_env()),
            sent: None,
            surfaces: Surfaces::default(),
            lyrics: LyricsLookup::default(),
            prefetch: None,
            answers_tx,
            answers_rx,
            last_skip: None,
            wave: Wave::default(),
            streams: Streams::default(),
            pids: EndpointPids::default(),
            peek: None,
            covers,
            prefs,
        })
    }

    async fn run(mut self) -> anyhow::Result<()> {
        let mut shown_rx = self.ctx.shown();
        self.surfaces = Surfaces::of(&shown_rx.borrow());
        self.streams.follow(self.surfaces.panel);
        self.publish_lyrics_state("", LyricsState::None);
        self.settle().await;
        let choice_watch = Inotify::new()?;
        if let Err(e) = choice_watch.add(&self.runtime, inotify::dir_changes()) {
            log::warn!(
                "media: watching {} for the choice: {e}",
                self.runtime.display()
            );
        }
        let mut tick_at: Option<Instant> = None;
        loop {
            if self.surfaces.following() && self.chosen_is_playing() {
                tick_at.get_or_insert(Instant::now() + TICK);
            } else {
                tick_at = None;
            }
            self.run_wave();
            tokio::select! {
                event = self.events.recv() => {
                    let Some(event) = event else { anyhow::bail!("the session bus went away") };
                    self.take(event);
                    while let Ok(event) = self.events.try_recv() {
                        self.take(event);
                    }
                    self.settle().await;
                }
                changes = choice_watch.events() => {
                    let choice_changed = changes?
                        .iter()
                        .any(|change| change.name.as_deref() == Some(CHOICE_FILE_NAME));
                    if choice_changed && self.players.choice_file() {
                        self.publish().await;
                    }
                }
                () = sleep_until(tick_at) => {
                    tick_at = None;
                    self.publish().await;
                }
                () = sleep_until(self.prefetch.as_ref().map(|p| p.at)) => self.publish().await,
                Some(answer) = self.answers_rx.recv() => self.lyrics_answered(answer),
                changed = shown_rx.changed() => {
                    changed?;
                    let surfaces = Surfaces::of(&shown_rx.borrow());
                    self.surfaces_changed(surfaces).await;
                }
                levels = self.wave.next_levels() => self.ctx.val(WAVE_TOPIC, json!(levels)),
                () = self.streams.changed() => self.publish().await,
                () = self.covers.finished() => self.publish().await,
                () = self.prefs.changed() => self.prefs.save_if_changed(&self.ctx.hub).await,
                cmd = self.ctx.cmd() => self.command(cmd).await,
            }
        }
    }

    async fn surfaces_changed(&mut self, surfaces: Surfaces) {
        if surfaces == self.surfaces {
            return;
        }
        self.surfaces = surfaces;
        if !surfaces.panel {
            self.peek = None;
        }
        self.streams.follow(surfaces.panel);
        self.publish().await;
    }

    fn run_wave(&mut self) {
        let drawn = self.surfaces.lock || (self.surfaces.panel && self.peek.is_none());
        let wanted = drawn && self.chosen_is_playing();
        if self.wave.run(wanted, &self.runtime) == wave::Change::Silenced {
            self.ctx.val(WAVE_TOPIC, json!(wave::SILENT));
        }
    }

    fn chosen_is_playing(&self) -> bool {
        self.players
            .get(&self.players.chosen)
            .is_some_and(|p| p.status == Status::Playing)
    }

    fn take(&mut self, event: Event) {
        let mono = mono();
        match event {
            Event::Appeared(player) => self.players.manage(player, Arrival::WhileRunning, mono),
            Event::Vanished(instance) => {
                self.identities.remove(&instance);
                self.pids.forget(&instance);
                self.players.vanished(&instance);
            }
            Event::Status(instance, status) => self.players.status(&instance, status, mono),
            Event::Metadata(instance, meta) => self.players.metadata(&instance, meta),
            Event::Can(instance, can) => self.players.can(&instance, can),
            Event::Seeked(instance, position) => {
                self.players.on_seeked(&instance, position, now_s());
            }
        }
    }

    async fn settle(&mut self) {
        let touched = self.players.take_resample();
        for instance in &touched {
            let asked = mpris::position(&self.conn, instance).await;
            self.players
                .position(instance, Reading::Asked(asked), now_s());
        }
        if !touched.is_empty() {
            self.players.save_clock();
        }
        self.publish().await;
    }

    async fn tabs(&mut self, hidden: &[HiddenSource]) -> Vec<view::Tab> {
        let shown = self.players.shown();
        let mut tabs = Vec::new();
        for player in &shown {
            let identity = self.identity(&player.instance).await;
            let on = self
                .players
                .track(&player.instance)
                .map(|t| text::display_names(&t.names()).title)
                .unwrap_or_default();
            tabs.push(view::Tab {
                id: player.instance.clone(),
                identity,
                on,
                hidden_of: None,
            });
            tabs.extend(hidden_tabs(hidden, |owner| owner == player.instance));
        }
        tabs.extend(hidden_tabs(hidden, |owner| {
            !shown.iter().any(|p| p.instance == owner)
        }));
        tabs
    }

    async fn hidden_sources(&mut self) -> Vec<HiddenSource> {
        if self.streams.items.is_empty() {
            return Vec::new();
        }
        let all: Vec<Player> = self.players.all().into_iter().cloned().collect();
        let mut endpoints = Vec::new();
        for player in all {
            let pid = self.pids.pid(&self.conn, &player.instance).await;
            let identity = self.identity(&player.instance).await;
            let showable = self.players.showable(&player.instance);
            let title = self
                .players
                .track(&player.instance)
                .map(|t| t.title)
                .unwrap_or_default();
            endpoints.push(Endpoint {
                playing: player.status == Status::Playing,
                instance: player.instance,
                identity,
                pid,
                showable,
                title,
            });
        }
        hidden::hidden(&endpoints, &self.streams.items, hidden::parent_in_proc)
    }

    fn peeked(&mut self, hidden: &[HiddenSource], player_shown: bool) -> Option<HiddenSource> {
        let asked = self
            .peek
            .as_ref()
            .and_then(|key| hidden.iter().find(|h| h.key == *key));
        let peeked = asked
            .or_else(|| hidden.first().filter(|_| !player_shown))
            .cloned();
        self.peek = peeked.as_ref().map(|h| h.key.clone());
        peeked
    }

    async fn publish(&mut self) {
        let hidden = self.hidden_sources().await;
        let current = self.players.current();
        let peeked = self.peeked(&hidden, current.is_some());
        let active = match (&peeked, &current) {
            (Some(source), _) => source.key.clone(),
            (None, Some(player)) => player.instance.clone(),
            (None, None) => String::new(),
        };
        let tabs = self.tabs(&hidden).await;
        self.ctx
            .list("media.players", view::players(&tabs, &active));
        let now = if let Some(player) = current {
            self.player_now(&player).await
        } else {
            self.sent = None;
            self.lyrics_for(None, false);
            view::now(None, None, 0)
        };
        let now = match &peeked {
            Some(source) => view::peeked(now, source),
            None => now,
        };
        self.ctx.state("media.now", now);
    }

    async fn player_now(&mut self, player: &Player) -> Value {
        let track = self
            .players
            .track(&player.instance)
            .expect("a shown player has a track");
        let now = now_s();
        if self.players.would_ask(&player.instance, now) {
            let asked = mpris::position(&self.conn, &player.instance).await;
            self.players
                .position(&player.instance, Reading::Asked(asked), now);
        }
        let position = self
            .players
            .position(&player.instance, Reading::Estimate, now);
        let sent = self.position_to_send(player, &track, position, now);
        let identity = self.identity(&player.instance).await;
        let wanted = if self.surfaces.following() {
            Wanted::Download
        } else {
            Wanted::CachedOnly
        };
        let cover = self.covers.shown(&track.key(), &track.art, wanted);
        let now = view::now(
            Some(view::Shown {
                player,
                track: &track,
                identity: &identity,
                cover: &cover,
            }),
            sent.position,
            whole_ms(sent.at),
        );
        self.sent = Some(sent);
        self.lyrics_for(Some(&track), player.status == Status::Playing);
        now
    }

    fn position_to_send(
        &mut self,
        player: &Player,
        track: &Track,
        position: Option<f64>,
        now: f64,
    ) -> SentPosition {
        let fresh = SentPosition {
            player: player.instance.clone(),
            track: track.key(),
            position,
            at: now,
            rate: Rate::of(player.status),
        };
        match self.sent.take() {
            Some(sent) if sent.still_holds_for(&fresh) => sent,
            _ => fresh,
        }
    }

    async fn identity(&mut self, instance: &str) -> String {
        if let Some(identity) = self.identities.get(instance) {
            return identity.clone();
        }
        let identity = mpris::identity(&self.conn, instance).await;
        self.identities
            .insert(instance.to_string(), identity.clone());
        identity
    }

    fn publish_lyrics_state(&self, key: &str, state: LyricsState<'_>) {
        self.ctx
            .state("media.lyrics", view::lyrics_topic(key, state, 0.0));
    }

    fn lyrics_for(&mut self, track: Option<&Track>, playing: bool) {
        let Some(track) = track else {
            self.prefetch = None;
            if !self.lyrics.key.is_empty() {
                self.lyrics = LyricsLookup {
                    job: self.lyrics.job + 1,
                    ..LyricsLookup::default()
                };
                self.publish_lyrics_state("", LyricsState::None);
            }
            return;
        };
        let key = lyrics::lyrics_key(&track.title, &track.url, track.length);
        if key == self.lyrics.key {
            self.prefetch = None;
            return;
        }
        if !self.surfaces.following() && !self.prefetch_due(&key, playing) {
            return;
        }
        self.prefetch = None;
        self.lyrics.key.clone_from(&key);
        self.lyrics.found = None;
        self.lyrics.offset = 0.0;
        self.lyrics.job += 1;
        self.publish_lyrics_state(&key, LyricsState::Loading);
        self.look_up_lyrics(track.clone());
    }

    fn prefetch_due(&mut self, key: &str, playing: bool) -> bool {
        if !playing {
            self.prefetch = None;
            return false;
        }
        if let Some(prefetch) = self.prefetch.as_ref().filter(|p| p.key == key) {
            return Instant::now() >= prefetch.at;
        }
        self.prefetch = Some(Prefetch {
            key: key.to_string(),
            at: Instant::now() + PREFETCH_AFTER,
        });
        false
    }

    async fn retry_missing_lyrics(&mut self) {
        let missing = self
            .lyrics
            .found
            .as_ref()
            .is_some_and(|found| found.lyrics.is_none());
        if !missing {
            return;
        }
        self.lyrics.key.clear();
        self.publish().await;
    }

    fn look_up_lyrics(&self, track: Track) {
        let job = self.lyrics.job;
        let http = Arc::clone(&self.http);
        let cache = self.cache.clone();
        let key = self.lyrics.key.clone();
        let answers = self.answers_tx.clone();
        tokio::task::spawn_blocking(move || {
            let wanted = lyrics::Track {
                names: track.names(),
                length: track.length,
            };
            let found = lyrics::find_lyrics(http.as_ref(), &cache, &wanted, now_s());
            let saved_shift = found
                .lyrics
                .as_ref()
                .and_then(|l| view::saved_shift(&cache, &key, l));
            let answer = LyricsAnswer {
                job,
                found,
                saved_shift,
            };
            if answers.send(answer).is_err() {
                log::debug!("media: lyrics found after the module stopped");
            }
        });
    }

    fn lyrics_answered(&mut self, answer: LyricsAnswer) {
        if answer.job == self.lyrics.job {
            self.lyrics_found(answer.found, answer.saved_shift);
        }
    }

    fn lyrics_found(&mut self, found: FoundLyrics, saved_shift: Option<f64>) {
        let set_by_hand =
            lyrics::load_offset(&self.runtime.join(OFFSET_FILE_NAME), &self.lyrics.key);
        let offset = set_by_hand.or(saved_shift).unwrap_or(0.0);
        self.lyrics.offset = offset;
        let found = self.lyrics.found.insert(found);
        self.ctx.state(
            "media.lyrics",
            view::lyrics_topic(&self.lyrics.key, LyricsState::Found(found), offset),
        );
    }
}

fn hidden_tabs<'h>(
    hidden: &'h [HiddenSource],
    owned_by: impl Fn(&str) -> bool + 'h,
) -> impl Iterator<Item = view::Tab> + 'h {
    hidden
        .iter()
        .filter(move |h| owned_by(&h.owner))
        .map(|h| view::Tab {
            id: h.key.clone(),
            identity: h.app.clone(),
            on: h.title.clone(),
            hidden_of: Some(h.owner.clone()),
        })
}

#[expect(
    clippy::cast_possible_truncation,
    reason = "truncated as before, and any wall clock in ms fits an i64"
)]
fn whole_ms(seconds: f64) -> i64 {
    (seconds * 1000.0).trunc() as i64
}
