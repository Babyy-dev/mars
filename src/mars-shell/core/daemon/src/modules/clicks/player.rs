use std::io;
use std::os::fd::OwnedFd;
use std::sync::mpsc;
use std::sync::mpsc::Sender;
use std::thread;
use std::thread::JoinHandle;

use rustix::event::EventfdFlags;

use super::sound_presses::Controls;
use super::sound_presses::Sounds;
use super::sound_presses::sound_presses;

const ONE_WAKEUP: u64 = 1;

pub(super) struct Player {
    latest: Option<Sender<Sounds>>,
    wake: OwnedFd,
    thread: Option<JoinHandle<()>>,
}

impl Player {
    pub(super) fn start(sounds: Sounds) -> io::Result<Player> {
        let wake = rustix::event::eventfd(0, EventfdFlags::CLOEXEC | EventfdFlags::NONBLOCK)?;
        let (latest, receiver) = mpsc::channel();
        let controls = Controls {
            latest: receiver,
            wake: wake.try_clone()?,
        };
        let thread = thread::Builder::new()
            .name("clicks".into())
            .spawn(move || sound_presses(&controls, sounds))?;
        Ok(Player {
            latest: Some(latest),
            wake,
            thread: Some(thread),
        })
    }

    pub(super) fn update_if_running(&self, sounds: Sounds) {
        if let Some(latest) = &self.latest
            && latest.send(sounds).is_ok()
        {
            self.wake();
        }
    }

    pub(super) async fn stop(mut self) {
        self.ask_to_stop();
        let Some(thread) = self.thread.take() else {
            return;
        };
        match tokio::task::spawn_blocking(move || thread.join()).await {
            Ok(Ok(())) => {}
            Ok(Err(_)) => log::warn!("clicks: the sound thread panicked"),
            Err(error) => log::warn!("clicks: waiting for the sound thread: {error}"),
        }
    }

    fn ask_to_stop(&mut self) {
        self.latest = None;
        self.wake();
    }

    fn wake(&self) {
        rustix::io::write(&self.wake, &ONE_WAKEUP.to_ne_bytes())
            .expect("an eventfd counter read on every wakeup never fills");
    }
}

impl Drop for Player {
    fn drop(&mut self) {
        self.ask_to_stop();
    }
}
