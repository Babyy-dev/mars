use std::fs;
use std::future;
use std::os::fd::OwnedFd;
use std::path::PathBuf;
use std::sync::Arc;
use std::task::Poll;
use std::time::Duration;

use futures_util::FutureExt;
use rustix::fs::{Mode, OFlags};
use rustix::io::Errno;
use tokio::io::unix::AsyncFd;
use tokio::time::Instant;

use super::daemon::Effects;
use super::info::{self, PoweredBy};
use super::sys::Sys;

const BOOST_PREFERENCE: &str = "performance";
const HOLD: Duration = Duration::from_millis(1500);
const INPUT_CLASS: &str = "sys/class/input";
const UDEV_DATA: &str = "run/udev/data";
const DEVICE_NODES: &str = "dev/input";
const READ_BYTES: usize = 4096;
const ACTED_THROUGH: [&str; 5] = ["KEYBOARD", "MOUSE", "TOUCHPAD", "TOUCHSCREEN", "TABLET"];

struct Device {
    node: PathBuf,
    fd: AsyncFd<OwnedFd>,
}

enum Queued {
    Nothing,
    Input,
    Gone,
}

fn read_off(fd: &OwnedFd) -> Queued {
    let mut buf = [0u8; READ_BYTES];
    let mut queued = Queued::Nothing;
    loop {
        match rustix::io::read(fd, &mut buf) {
            Ok(0) => return Queued::Gone,
            Ok(_) => queued = Queued::Input,
            Err(Errno::AGAIN) => return queued,
            Err(Errno::INTR) => {}
            Err(_) => return Queued::Gone,
        }
    }
}

impl Device {
    fn open(node: PathBuf) -> Option<Device> {
        let fd = rustix::fs::open(
            &node,
            OFlags::RDONLY | OFlags::NONBLOCK | OFlags::CLOEXEC,
            Mode::empty(),
        )
        .ok()?;
        let fd = crate::util::readable_fd(fd).ok()?;
        Some(Device { node, fd })
    }

    fn take_queue(&self) -> Queued {
        let queued = read_off(self.fd.get_ref());
        if let Some(Ok(mut stale)) = self.fd.readable().now_or_never() {
            stale.clear_ready();
        }
        queued
    }
}

pub(super) struct Boost {
    sys: Arc<Sys>,
    acting: bool,
    following: Option<(String, PoweredBy)>,
    devices: Vec<Device>,
    rest: Option<&'static str>,
    until: Option<Instant>,
    watching: bool,
}

impl Boost {
    pub(super) fn new(sys: Arc<Sys>, effects: &Effects) -> Boost {
        Boost {
            sys,
            acting: matches!(effects, Effects::Act(_)),
            following: None,
            devices: Vec::new(),
            rest: None,
            until: None,
            watching: false,
        }
    }

    pub(super) fn until(&self) -> Option<Instant> {
        self.until
    }

    pub(super) async fn rescan(&mut self) {
        if !self.acting {
            return;
        }
        let sys = Arc::clone(&self.sys);
        let Ok(nodes) = tokio::task::spawn_blocking(move || input_nodes(&sys)).await else {
            return;
        };
        let open: Vec<&PathBuf> = self.devices.iter().map(|d| &d.node).collect();
        if open.iter().copied().eq(nodes.iter()) {
            return;
        }
        self.devices = nodes.into_iter().filter_map(Device::open).collect();
    }

    pub(super) async fn follow(&mut self, profile: &str, powered_by: PoweredBy) {
        let followed = self
            .following
            .as_ref()
            .is_some_and(|(mode, source)| mode == profile && *source == powered_by);
        if !self.acting || followed {
            return;
        }
        self.following = Some((profile.to_owned(), powered_by));
        self.rest = info::resting_preference(profile, powered_by);
        let Some(rest) = self.rest else { return };
        let now = if self.until.is_none() {
            rest
        } else {
            BOOST_PREFERENCE
        };
        self.set_preference(now).await;
        self.watching = self.until.is_none() && rest != BOOST_PREFERENCE;
    }

    pub(super) async fn first_input(&self) {
        if !self.watching || self.devices.is_empty() {
            return future::pending().await;
        }
        future::poll_fn(|cx| {
            let ready = self
                .devices
                .iter()
                .any(|d| d.fd.poll_read_ready(cx).is_ready());
            if ready {
                Poll::Ready(())
            } else {
                Poll::Pending
            }
        })
        .await;
    }

    pub(super) async fn acted(&mut self) {
        self.take_queues();
        self.set_preference(BOOST_PREFERENCE).await;
        self.watching = false;
        self.until = Some(Instant::now() + HOLD);
    }

    pub(super) async fn hold_ran_out(&mut self) {
        if self.take_queues() {
            self.until = Some(Instant::now() + HOLD);
            return;
        }
        self.until = None;
        if let Some(rest) = self.rest {
            self.set_preference(rest).await;
            self.watching = rest != BOOST_PREFERENCE;
        }
    }

    fn take_queues(&mut self) -> bool {
        let mut any_input = false;
        self.devices.retain(|device| match device.take_queue() {
            Queued::Nothing => true,
            Queued::Input => {
                any_input = true;
                true
            }
            Queued::Gone => false,
        });
        any_input
    }

    async fn set_preference(&self, preference: &'static str) {
        let sys = Arc::clone(&self.sys);
        let set = tokio::task::spawn_blocking(move || {
            sys.set_energy_preference_where_allowed(preference);
        });
        if let Err(e) = set.await {
            log::warn!("power: energy preference: {e}");
        }
    }
}

fn input_nodes(sys: &Sys) -> Vec<PathBuf> {
    let Ok(listing) = fs::read_dir(sys.path(INPUT_CLASS)) else {
        return Vec::new();
    };
    let mut names: Vec<String> = listing
        .flatten()
        .filter_map(|e| e.file_name().into_string().ok())
        .filter(|name| name.starts_with("event"))
        .collect();
    names.sort();
    names
        .into_iter()
        .filter(|name| acted_through(sys, name))
        .map(|name| sys.path(DEVICE_NODES).join(name))
        .collect()
}

fn acted_through(sys: &Sys, event: &str) -> bool {
    let class = sys.path(INPUT_CLASS).join(event);
    let Ok(numbers) = fs::read_to_string(class.join("dev")) else {
        return false;
    };
    let record = sys
        .path(UDEV_DATA)
        .join(format!("c{}", crate::util::py::strip(&numbers)));
    let labels = fs::read_to_string(record).unwrap_or_default();
    ACTED_THROUGH
        .iter()
        .any(|kind| labels.contains(&format!("E:ID_INPUT_{kind}=1")))
}
