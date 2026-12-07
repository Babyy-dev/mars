use std::future;
use std::io;
use std::path::PathBuf;
use std::sync::Arc;

use anyhow::Context;
use tokio::sync::mpsc::{self, UnboundedSender};
use tokio::task;

use super::admin_prompts::{self, PamWatch};
use super::enrol::Enrol;
use super::fprintd;
use super::heard::Heard;
use super::lid::LidSwitch;
use super::names::NamesWrites;
use super::page::{self, Changing, PageFacts, PageView};
use super::reader::{self, Confirming, KnownReaders, Listing, UsbId};
use super::removal::Removing;
use super::unlock::UnlockState;
use super::unlocking::{Unlocking, Wanting};
use crate::hub::Shown;
use crate::module::Ctx;
use crate::modules::theme::trial::SettingsFiles;
use crate::util::send_if_listening;
use crate::util::system_root;
use crate::util::uevent::{self, Uevents};

pub(super) const TOPIC: &str = "fingerprint";
pub(super) const READER_TOPIC: &str = "fingerprint.reader";
pub(super) const UNLOCK_TOPIC: &str = "fingerprint.unlock";
pub(super) const EVENTS: &str = "fingerprint.events";
const UNLOCK_PROMPT: &str = "unlock";
const LOCK_SURFACE: &str = "lock";

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(super) struct Screen {
    pub(super) locked: bool,
    pub(super) prompt: bool,
}

impl Screen {
    fn of(shown: &Shown) -> Screen {
        let prompt = shown.contains(UNLOCK_PROMPT);
        Screen {
            locked: prompt || shown.contains(LOCK_SURFACE),
            prompt,
        }
    }
}

pub(super) struct Owner {
    pub(super) root: PathBuf,
    pub(super) files: SettingsFiles,
    pub(super) heard: UnboundedSender<Heard>,
    pub(super) sysfs_listing: Listing,
    pub(super) confirming: Option<Confirming>,
    pub(super) listing: Listing,
    pub(super) known_readers: Option<Arc<KnownReaders>>,
    pub(super) followed: bool,
    pub(super) page_generation: u64,
    pub(super) page: Option<PageFacts>,
    pub(super) pam_watch: Option<PamWatch>,
    pub(super) uevents: Option<Uevents>,
    pub(super) screen: Screen,
    pub(super) unlocking: Unlocking,
    pub(super) enrol: Option<Enrol>,
    pub(super) enrol_generation: u64,
    pub(super) removing: Option<Removing>,
    pub(super) names: NamesWrites,
    pub(super) changing: Changing,
}

pub(super) async fn run(ctx: &Ctx) -> anyhow::Result<()> {
    let (heard_tx, mut heard) = mpsc::unbounded_channel();
    let mut followed = ctx
        .hub
        .subscribed(TOPIC)
        .context("the fingerprint topic isn't declared")?;
    let mut shown = ctx.shown();
    let mut owner = Owner {
        root: system_root(),
        files: SettingsFiles::of(&ctx.opts.dir),
        heard: heard_tx,
        sysfs_listing: Listing::default(),
        confirming: None,
        listing: Listing::default(),
        known_readers: None,
        followed: false,
        page_generation: 0,
        page: None,
        pam_watch: None,
        uevents: Uevents::open()
            .inspect_err(|error| log::info!("fingerprint: not following USB devices: {error}"))
            .ok(),
        screen: Screen::default(),
        unlocking: Unlocking::default(),
        enrol: None,
        enrol_generation: 0,
        removing: None,
        names: NamesWrites::default(),
        changing: Changing::default(),
    };
    owner.publish_reader(ctx);
    owner.publish_page(ctx);
    owner.publish_unlock(ctx);
    owner.rescan(ctx);
    owner.follow(ctx, *followed.borrow_and_update());
    owner.screen_changed(ctx, Screen::of(&shown.borrow_and_update()));
    loop {
        tokio::select! {
            changed = followed.changed() => {
                changed?;
                owner.follow(ctx, *followed.borrow_and_update());
            }
            changed = shown.changed() => {
                changed?;
                owner.screen_changed(ctx, Screen::of(&shown.borrow_and_update()));
            }
            Some(news) = heard.recv() => owner.heard(ctx, news),
            changed = usb_changed(owner.uevents.as_ref()) => owner.usb_changed(ctx, changed),
            shut = lid_changed(owner.unlocking.lid()) => owner.lid_changed(ctx, shut),
            changed = pam_changed(owner.pam_watch.as_ref()) => owner.pam_changed(ctx, changed),
            cmd = ctx.cmd() => owner.answer(ctx, cmd),
        }
    }
}

async fn usb_changed(uevents: Option<&Uevents>) -> io::Result<bool> {
    let Some(uevents) = uevents else {
        return future::pending().await;
    };
    let messages = uevents.messages_carrying(uevent::USB).await?;
    Ok(messages.iter().any(reader::is_usb_device_change))
}

async fn lid_changed(lid: Option<&LidSwitch>) -> io::Result<bool> {
    let Some(lid) = lid else {
        return future::pending().await;
    };
    lid.shut_changed().await
}

async fn pam_changed(watch: Option<&PamWatch>) -> io::Result<bool> {
    let Some(watch) = watch else {
        return future::pending().await;
    };
    watch.changed().await
}

impl Owner {
    pub(super) fn publish_reader(&self, ctx: &Ctx) {
        ctx.state(READER_TOPIC, self.listing.to_json());
    }

    pub(super) fn publish_page(&self, ctx: &Ctx) {
        let view = PageView {
            listing: self.listing,
            facts: self.page.as_ref(),
            enrol: self.enrol.as_ref(),
            changing: self.changing,
            removing: self
                .removing
                .as_ref()
                .map(Removing::slots)
                .unwrap_or_default(),
        };
        ctx.state(TOPIC, view.to_json());
    }

    pub(super) fn publish_unlock(&self, ctx: &Ctx) {
        ctx.state(UNLOCK_TOPIC, self.unlocking.to_json());
    }

    fn rescan(&self, ctx: &Ctx) {
        let root = self.root.clone();
        let known = self.known_readers.clone();
        let heard = self.heard.clone();
        ctx.spawn(async move {
            match task::spawn_blocking(move || reader::scan(&root, known)).await {
                Ok(scan) => send_if_listening(&heard, Heard::Scanned(scan)),
                Err(error) => log::warn!("fingerprint: scanning USB devices: {error}"),
            }
        });
    }

    pub(super) fn ask_fprintd_about(&self, ctx: &Ctx, usb: UsbId) {
        let heard = self.heard.clone();
        ctx.spawn(async move {
            let serves = fprintd::serves_a_device().await;
            send_if_listening(&heard, Heard::FprintdAnswered { usb, serves });
        });
    }

    pub(super) fn read_page(&mut self, ctx: &Ctx) {
        self.page_generation += 1;
        let generation = self.page_generation;
        let reading = page::read(self.root.clone(), self.files.clone(), self.listing);
        let heard = self.heard.clone();
        ctx.spawn(async move {
            let facts = reading.await;
            send_if_listening(&heard, Heard::PageRead { generation, facts });
        });
    }

    fn follow(&mut self, ctx: &Ctx, followed: bool) {
        if followed == self.followed {
            return;
        }
        self.followed = followed;
        self.page = None;
        if followed {
            self.pam_watch = PamWatch::of(&self.root);
            self.read_page(ctx);
        } else {
            self.page_generation += 1;
            self.pam_watch = None;
            self.enrol = None;
        }
        self.publish_page(ctx);
    }

    fn screen_changed(&mut self, ctx: &Ctx, screen: Screen) {
        if screen.prompt && !self.screen.prompt {
            self.unlocking.prompt_shown_again();
        }
        self.screen = screen;
        if !screen.locked {
            self.unlocking.lock_ended();
        }
        let ended_enrol = self.enrol.take_if(|_| screen.locked).is_some();
        let ended_removal = self.removing.take_if(|_| screen.locked).is_some();
        if ended_enrol || ended_removal {
            self.publish_page(ctx);
        }
        self.rethink_unlock(ctx);
    }

    pub(super) fn unlock_unwanted(&self, ctx: &Ctx) -> Option<UnlockState> {
        if !self.screen.prompt {
            return Some(UnlockState::Off);
        }
        if ctx.acting().is_err() {
            return Some(UnlockState::Observing);
        }
        if !self.listing.listed() {
            return Some(UnlockState::NoReader);
        }
        None
    }

    pub(super) fn rethink_unlock(&mut self, ctx: &Ctx) {
        if let Some(state) = self.unlock_unwanted(ctx) {
            self.unlocking.stop(state);
        } else {
            let wanting = Wanting {
                root: &self.root,
                files: &self.files,
                heard: &self.heard,
            };
            self.unlocking.want(ctx, &wanting);
        }
        self.publish_unlock(ctx);
    }

    fn usb_changed(&mut self, ctx: &Ctx, changed: io::Result<bool>) {
        match changed {
            Ok(true) => self.rescan(ctx),
            Ok(false) => {}
            Err(error) => {
                log::warn!("fingerprint: following USB devices: {error}");
                self.uevents = None;
            }
        }
    }

    fn lid_changed(&mut self, ctx: &Ctx, shut: io::Result<bool>) {
        match shut {
            Ok(true) => self.unlocking.rest(UnlockState::NoReader),
            Ok(false) if self.unlocking.rests_on_the_lid() => {
                self.unlocking.rest(UnlockState::NoReader);
                return self.rethink_unlock(ctx);
            }
            Ok(false) => return,
            Err(error) => {
                log::info!("fingerprint: following the lid: {error}");
                self.unlocking.stop_following_the_lid();
                return;
            }
        }
        self.publish_unlock(ctx);
    }

    fn pam_changed(&mut self, ctx: &Ctx, changed: io::Result<bool>) {
        match changed {
            Ok(true) if !self.changing.any() => {
                let root = self.root.clone();
                let heard = self.heard.clone();
                ctx.spawn(async move {
                    match task::spawn_blocking(move || admin_prompts::read(&root)).await {
                        Ok(admin) => send_if_listening(&heard, Heard::AdminRead(admin)),
                        Err(error) => log::warn!("fingerprint: reading the PAM files: {error}"),
                    }
                });
            }
            Ok(_) => {}
            Err(error) => {
                log::info!("fingerprint: following the PAM files: {error}");
                self.pam_watch = None;
            }
        }
    }
}
