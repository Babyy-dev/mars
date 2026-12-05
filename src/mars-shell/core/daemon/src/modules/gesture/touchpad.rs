use std::ffi::CString;
use std::fs;
use std::path::PathBuf;
use std::thread;
use std::time::Duration;
use std::time::Instant;

use serde_json::Value;
use tokio::sync::mpsc::UnboundedReceiver;
use tokio::sync::mpsc::UnboundedSender;

use super::libinput::Gestures;
use super::libinput::SwipeEvent;
use super::libinput::Touchpad;
use super::track::Hyprland;
use super::track::OptionKind;
use super::track::Track;
use super::vertical::Rise;
use super::vertical::Vertical;
use crate::modules::hypr::socket;
use crate::util::send_if_listening;

const LOOK_AGAIN_AFTER: Duration = Duration::from_secs(30);
const STOP_CHECK_EVERY: Duration = Duration::from_millis(500);

#[derive(Debug, Clone, Copy, PartialEq)]
pub(super) enum Fingers {
    Swipe(Swipe),
    Rise { fingers: i32, rise: Rise },
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub(super) enum Swipe {
    Move { from: i64, to: i64, progress: f64 },
    End { from: i64, to: Option<i64> },
}

#[must_use]
fn touchpad_path() -> Option<String> {
    let root = std::env::var_os("MARS_SYSROOT")
        .filter(|v| !v.is_empty())
        .map_or_else(|| PathBuf::from("/"), PathBuf::from);
    let mut devices: Vec<PathBuf> = fs::read_dir(root.join("sys/class/input"))
        .ok()?
        .flatten()
        .map(|entry| entry.path())
        .filter(|path| {
            path.file_name()
                .is_some_and(|name| name.to_string_lossy().starts_with("event"))
        })
        .collect();
    devices.sort();
    devices.into_iter().find_map(|device| {
        let name = fs::read_to_string(device.join("device/name")).ok()?;
        let event = device.file_name()?.to_string_lossy().into_owned();
        name.to_lowercase()
            .contains("touchpad")
            .then(|| format!("/dev/input/{event}"))
    })
}

struct LiveHyprland;

impl Hyprland for LiveHyprland {
    fn option(&mut self, name: &str, kind: OptionKind) -> Option<Value> {
        socket::query_blocking(&format!("getoption {name}"))
            .ok()?
            .get(kind.as_str())
            .cloned()
    }

    fn query(&mut self, what: &str) -> Option<Value> {
        socket::query_blocking(what).ok()
    }

    fn touchpad_off(&mut self) -> bool {
        mars_core_proto::paths::runtime_dir()
            .join("mars-touchpad-off")
            .exists()
    }
}

pub(super) fn follow_swipes(swipes: &UnboundedSender<Fingers>, mut speeds: UnboundedReceiver<f64>) {
    let library = match Gestures::load() {
        Ok(library) => library,
        Err(error) => {
            log::warn!("gesture: {error}; the bar's pill moves only after a swipe");
            return;
        }
    };
    let Some(touchpad) = open_touchpad(&library, swipes) else {
        return;
    };
    log::info!("gesture: following the touchpad's three- and four-finger swipes");
    let speed = LiveHyprland
        .option("input:sensitivity", OptionKind::Float)
        .and_then(|v| v.as_f64())
        .unwrap_or(0.0);
    touchpad.set_pointer_speed(speed);
    let mut track: Option<Track> = None;
    let mut rise: Option<Vertical> = None;
    while !swipes.is_closed() {
        if !touchpad.wait_until_readable() {
            continue;
        }
        while let Ok(speed) = speeds.try_recv() {
            touchpad.set_pointer_speed(speed);
        }
        for event in touchpad.swipe_events() {
            if let Some(swipe) = track_event(&mut track, event) {
                send_if_listening(swipes, Fingers::Swipe(swipe));
            }
            if let Some((fingers, moved)) = rise_event(&mut rise, event) {
                send_if_listening(
                    swipes,
                    Fingers::Rise {
                        fingers,
                        rise: moved,
                    },
                );
            }
        }
    }
}

fn open_touchpad<'lib>(
    library: &'lib Gestures,
    swipes: &UnboundedSender<Fingers>,
) -> Option<Touchpad<'lib>> {
    let mut warned = false;
    loop {
        if swipes.is_closed() {
            return None;
        }
        let path = touchpad_path();
        let opened = path
            .as_deref()
            .and_then(|p| CString::new(p).ok())
            .and_then(|p| library.open(&p));
        if opened.is_some() {
            return opened;
        }
        if !warned {
            log::warn!(
                "gesture: can't read the touchpad ({}); the bar's pill moves only after a swipe",
                path.as_deref().unwrap_or("none found")
            );
            warned = true;
        }
        let look_again_at = Instant::now() + LOOK_AGAIN_AFTER;
        while Instant::now() < look_again_at {
            if swipes.is_closed() {
                return None;
            }
            thread::sleep(STOP_CHECK_EVERY);
        }
    }
}

fn track_event(track: &mut Option<Track>, event: SwipeEvent) -> Option<Swipe> {
    match event {
        SwipeEvent::Begin { fingers } => {
            *track = Some(Track::new(fingers));
            None
        }
        SwipeEvent::Update { dx, dy, .. } => {
            let following = track.as_mut()?;
            let (progress, to) = following.update(dx, dy, &mut LiveHyprland)?;
            Some(Swipe::Move {
                from: following.begin_id,
                to,
                progress,
            })
        }
        SwipeEvent::End => {
            let ended = track.take().filter(Track::is_following)?;
            Some(Swipe::End {
                from: ended.begin_id,
                to: ended.end(),
            })
        }
    }
}

fn rise_event(rise: &mut Option<Vertical>, event: SwipeEvent) -> Option<(i32, Rise)> {
    match event {
        SwipeEvent::Begin { fingers } => {
            *rise = Some(Vertical::new(fingers, LiveHyprland.touchpad_off()));
            None
        }
        SwipeEvent::Update { raw, .. } => {
            let following = rise.as_mut()?;
            following
                .update(raw)
                .map(|moved| (following.fingers, moved))
        }
        SwipeEvent::End => {
            let ended = rise.take()?;
            ended.end().map(|moved| (ended.fingers, moved))
        }
    }
}
