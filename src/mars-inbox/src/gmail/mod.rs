//! The Gmail daemon: one account over IMAP (reading, and changes as they happen) and SMTP
//! (answers), signed in with an app password. A thread is a chat, a mail a message.
//!
//! Two connections: one waits in IDLE on All Mail and wakes the other, which asks what
//! changed since it last looked (CONDSTORE) and does whatever the shell asks.

mod files;
mod imap;
mod login;
mod mail;
mod notes;
mod send;
mod sync;

use std::collections::HashMap;
use std::path::PathBuf;
use std::sync::{Arc, Mutex, OnceLock};
use std::time::{Duration, Instant};

use anyhow::{Result, anyhow, bail};
use log::{error, info, warn};
use tokio::sync::{Notify, oneshot};

use crate::bus::{Backend, Bus, Reply, State};
use crate::chat_notes;
use crate::store::{Shown, Store};
use imap::{Folders, Refused, Session};
use login::Login;
use mail::Mail;
use sync::Arrival;

pub const APP: &str = "Gmail";
const EXIT_LOGGED_OUT: i32 = 3;
/// The shell repeats Viewing while a chat is on screen; past this it isn't any more.
const VIEWING_FOR: Duration = Duration::from_secs(50);
/// Gmail ends an IDLE after 29 minutes, and a quiet connection can die on the way sooner.
const IDLE_FOR: Duration = Duration::from_secs(10 * 60);
const RETRY_AFTER: Duration = Duration::from_secs(30);

pub struct Gm {
    store: Arc<Store>,
    state_dir: PathBuf,
    media: PathBuf,
    notes: chat_notes::Notes,
    bus: OnceLock<Bus>,
    login: Mutex<Option<Login>>,
    /// The connection that does the work; none until signed in, or after it broke.
    work: tokio::sync::Mutex<Option<Session>>,
    folders: Mutex<Folders>,
    /// While nobody is signed in: what `SignIn` tells once a login worked.
    signing_in: Mutex<Option<oneshot::Sender<()>>>,
    /// The newest inbox mails at the last look, by UID: the thread each is in.
    inbox: Mutex<HashMap<u32, u64>>,
    viewing: Mutex<(String, Instant)>,
    /// Something changed in the account (the watching connection saw it).
    changed: Notify,
    /// Someone signed in (the watching connection waits for it after a refused login).
    signed_in: Notify,
}

impl Gm {
    fn login(&self) -> Result<Login> {
        self.login.lock().unwrap().clone().ok_or_else(|| anyhow!("not signed in"))
    }

    fn address(&self) -> String {
        self.login.lock().unwrap().as_ref().map(|login| login.address.clone()).unwrap_or_default()
    }

    fn folders(&self) -> Folders {
        self.folders.lock().unwrap().clone()
    }

    fn on_screen(&self, chat: &str) -> bool {
        let viewing = self.viewing.lock().unwrap();
        viewing.0 == chat && viewing.1.elapsed() < VIEWING_FOR
    }

    async fn set_state(&self, state: State, code: &str) {
        if let Some(bus) = self.bus.get() {
            bus.set_state(state, code).await;
        }
    }

    async fn chat_changed(&self, chat: &str) {
        if let Some(bus) = self.bus.get() {
            bus.chat_changed(chat).await;
            bus.unread_changed().await;
        }
    }

    async fn announce(&self, chat: &str, id: &str) {
        if let (Some(bus), Ok(Some(shown))) = (self.bus.get(), self.store.message(chat, id)) {
            bus.message(chat, shown).await;
        }
    }

    async fn open(&self) -> Result<Session> {
        let login = self.login()?;
        let (session, folders) = imap::connect(&login.address, &login.password).await?;
        *self.folders.lock().unwrap() = folders;
        Ok(session)
    }

    /// Runs `job` on the working connection, opening one first if there is none, giving up
    /// on it after imap::LONGEST. A connection that broke on the way is let go: the next
    /// job opens a fresh one.
    async fn with_session<T>(&self, job: impl AsyncFnOnce(&mut Session, &Folders) -> Result<T>) -> Result<T> {
        let mut work = self.work.lock().await;
        let mut session = match work.take() {
            Some(session) => session,
            None => self.open().await?,
        };
        let folders = self.folders();
        let done = imap::bounded(job(&mut session, &folders)).await;
        if !matches!(&done, Err(e) if imap::broken(e)) {
            *work = Some(session);
        }
        done
    }

    /// The mail kept as `message` in `chat`, and its text.
    fn kept(&self, chat: &str, message: &str) -> Result<Mail> {
        let (raw, _) = self.store.raw(chat, message)?.ok_or_else(|| anyhow!("no such mail"))?;
        let mut mail: Mail = serde_json::from_slice(&raw.unwrap_or_default())?;
        mail.text = self.store.message(chat, message)?.map(|shown| shown.text).unwrap_or_default();
        Ok(mail)
    }

    /// Asks for an address and app password until one works (`hint`: the address last
    /// used); `SignIn` has kept it, and opened the working connection with it, by the end.
    async fn wait_for_sign_in(&self, hint: &str) {
        let (tx, rx) = oneshot::channel();
        *self.signing_in.lock().unwrap() = Some(tx);
        self.set_state(State::SignIn, hint).await;
        if rx.await.is_err() {
            std::process::exit(0);
        }
    }

    /// The store and the bus follow whoever is signed in: another account's mail is let go.
    async fn signed_in_as(&self) -> Result<()> {
        let address = self.address();
        info!("signed in as {address}");
        if self.store.meta("account").is_some_and(|was| was != address) {
            self.store.wipe()?;
            self.inbox.lock().unwrap().clear();
        }
        self.store.set_meta("account", &address)?;
        if let Some(bus) = self.bus.get() {
            bus.set_account(&address).await;
        }
        Ok(())
    }

    /// Google stopped taking the saved password (changed, or the app password revoked):
    /// says so, and waits for a login that works.
    async fn refused(&self, why: &Refused) -> Result<()> {
        error!("Gmail refused the saved login: {why}");
        let told = crate::notify::send(crate::notify::Notification {
            app: APP,
            icon: "dialog-warning",
            title: "Gmail signed out",
            body: "Google didn't accept the saved app password. Open Inbox to sign in again.",
            critical: true,
            ..Default::default()
        })
        .await;
        if let Err(e) = told {
            warn!("saying Gmail signed out: {e}");
        }
        self.wait_for_sign_in(&self.address()).await;
        self.signed_in_as().await
    }

    /// Opens the working connection, asking for another login while Google refuses the one
    /// there is, and trying again later while Gmail can't be reached.
    async fn connect(&self) -> Result<()> {
        loop {
            let Err(e) = self.with_session(async |_, _| Ok(())).await else { return Ok(()) };
            match e.downcast_ref::<Refused>() {
                Some(why) => self.refused(why).await?,
                None => {
                    warn!("connecting: {e:#}");
                    self.set_state(State::Connecting, "").await;
                    tokio::time::sleep(RETRY_AFTER).await;
                }
            }
        }
    }
}

impl Backend for Gm {
    fn send<'a>(&'a self, chat: &'a str, text: &'a str, reply_to: &'a str) -> Reply<'a, String> {
        Box::pin(async move { send::reply(self, chat, reply_to, text, false, &[]).await })
    }

    fn send_file<'a>(&'a self, chat: &'a str, path: &'a str, caption: &'a str) -> Reply<'a, String> {
        Box::pin(async move { send::reply(self, chat, "", caption, false, &[path.to_string()]).await })
    }

    fn reply<'a>(&'a self, chat: &'a str, message: &'a str, text: &'a str, everyone: bool, files: &'a [String]) -> Reply<'a, String> {
        Box::pin(async move { send::reply(self, chat, message, text, everyone, files).await })
    }

    fn mark_read<'a>(&'a self, chat: &'a str) -> Reply<'a, ()> {
        Box::pin(async move {
            sync::change_thread(self, chat, "+FLAGS.SILENT (\\Seen)").await?;
            self.store.set_read(chat)?;
            self.notes.forget(chat).await;
            self.chat_changed(chat).await;
            Ok(())
        })
    }

    fn mark_unread<'a>(&'a self, chat: &'a str) -> Reply<'a, ()> {
        Box::pin(async move {
            sync::change_newest(self, chat, "-FLAGS.SILENT (\\Seen)").await?;
            self.store.describe_chat(chat, true, None, Some(1), None, None)?;
            self.chat_changed(chat).await;
            Ok(())
        })
    }

    fn archive<'a>(&'a self, chat: &'a str, archived: bool) -> Reply<'a, ()> {
        Box::pin(async move {
            let change = if archived { "-X-GM-LABELS (\\Inbox)" } else { "+X-GM-LABELS (\\Inbox)" };
            sync::change_thread(self, chat, change).await?;
            self.store.describe_chat(chat, true, None, None, None, Some(archived))?;
            if archived {
                self.notes.forget(chat).await;
            }
            self.chat_changed(chat).await;
            Ok(())
        })
    }

    fn star<'a>(&'a self, chat: &'a str, message: &'a str, starred: bool) -> Reply<'a, ()> {
        Box::pin(async move {
            let change = if starred { "+FLAGS.SILENT (\\Flagged)" } else { "-FLAGS.SILENT (\\Flagged)" };
            sync::change_mail(self, message, change).await?;
            if self.store.set_starred(chat, message, starred)? {
                self.announce(chat, message).await;
            }
            Ok(())
        })
    }

    fn delete<'a>(&'a self, chat: &'a str, message: &'a str, _everyone: bool) -> Reply<'a, ()> {
        Box::pin(async move {
            sync::trash_mail(self, message).await?;
            if self.store.delete_message(chat, message)?
                && let Some(bus) = self.bus.get()
            {
                bus.deleted(chat, message).await;
                bus.chat_changed(chat).await;
            }
            Ok(())
        })
    }

    fn attachment<'a>(&'a self, chat: &'a str, message: &'a str, index: u32) -> Reply<'a, String> {
        Box::pin(async move { files::attachment(self, chat, message, index).await })
    }

    fn original<'a>(&'a self, _chat: &'a str, message: &'a str) -> Reply<'a, String> {
        Box::pin(async move { files::original(self, message).await })
    }

    fn picture(&self, _chat: &str) -> String {
        String::new()
    }

    fn media<'a>(&'a self, _chat: &'a str, _message: &'a str) -> Reply<'a, String> {
        Box::pin(async { bail!("a mail's files are its attachments") })
    }

    fn viewing(&self, chat: &str) {
        *self.viewing.lock().unwrap() = (chat.to_string(), Instant::now());
    }

    fn more_history<'a>(&'a self, _chat: &'a str) -> Reply<'a, ()> {
        Box::pin(async { Ok(()) })
    }

    fn logout(&self) -> Reply<'_, ()> {
        Box::pin(async move {
            if let Some(mut session) = self.work.lock().await.take()
                && let Err(e) = session.logout().await
            {
                warn!("signing out of IMAP: {e}");
            }
            Login::forget(&self.state_dir)?;
            self.store.wipe()?;
            tokio::spawn(async {
                tokio::time::sleep(Duration::from_millis(300)).await;
                std::process::exit(EXIT_LOGGED_OUT);
            });
            Ok(())
        })
    }

    fn sign_in<'a>(&'a self, address: &'a str, password: &'a str) -> Reply<'a, ()> {
        Box::pin(async move {
            let waiting = self.signing_in.lock().unwrap().take().ok_or_else(|| anyhow!("not waiting for a sign-in"))?;
            let login = Login::typed(address, password);
            let (session, folders) = match imap::connect(&login.address, &login.password).await {
                Ok(opened) => opened,
                Err(e) => {
                    *self.signing_in.lock().unwrap() = Some(waiting);
                    return Err(e);
                }
            };
            login.save(&self.state_dir)?;
            *self.folders.lock().unwrap() = folders;
            *self.work.lock().await = Some(session);
            *self.login.lock().unwrap() = Some(login);
            self.signed_in.notify_one();
            if waiting.send(()).is_err() {
                warn!("signed in, with nothing waiting for it");
            }
            Ok(())
        })
    }

    fn dress(&self, chat: &str, message: &mut Shown) {
        let Ok(mail) = self.kept(chat, &message.id) else { return };
        message.name = mail.from.called().to_string();
        message.title = mail.subject;
        message.html = mail.html;
        message.to = mail.to.iter().map(mail::Person::line).collect();
        message.cc = mail.cc.iter().map(mail::Person::line).collect();
        message.attachments = mail.attachments;
    }
}

/// The watching connection: IDLE on All Mail, waking the working one at every change and
/// every few minutes besides; opened again whenever it fails, and after a refused login
/// only once someone signed in again (Google holds repeated failed logins against you).
async fn watch(gm: Arc<Gm>) {
    loop {
        let Err(e) = idle(&gm).await;
        warn!("watching for changes: {e:#}");
        if e.is::<Refused>() {
            gm.signed_in.notified().await;
        } else {
            tokio::time::sleep(RETRY_AFTER).await;
        }
    }
}

/// Waits for changes until the connection fails; a fresh connection may have missed some,
/// so the working one looks at once.
async fn idle(gm: &Gm) -> Result<std::convert::Infallible> {
    let login = gm.login()?;
    let (mut session, _) = imap::connect(&login.address, &login.password).await?;
    loop {
        gm.changed.notify_one();
        let mut waiting = session.idle();
        imap::bounded(async { Ok(waiting.init().await?) }).await?;
        let (woken, _stop) = waiting.wait_with_timeout(IDLE_FOR);
        woken.await?;
        session = imap::bounded(async { Ok(waiting.done().await?) }).await?;
    }
}

pub async fn run(account: crate::Account) -> Result<()> {
    let state_dir = account.state_dir()?;
    let media = account.cache_dir()?.join("media");
    std::fs::create_dir_all(&media)?;
    let store = Store::open(&state_dir.join("inbox.db"))?;
    let gm = Arc::new(Gm {
        store: Arc::new(store),
        state_dir,
        media,
        notes: chat_notes::Notes::new(APP, "mail-unread"),
        bus: OnceLock::new(),
        login: Mutex::new(None),
        work: tokio::sync::Mutex::new(None),
        folders: Mutex::default(),
        signing_in: Mutex::new(None),
        inbox: Mutex::default(),
        viewing: Mutex::new((String::new(), Instant::now())),
        changed: Notify::new(),
        signed_in: Notify::new(),
    });
    let bus = Bus::start(&account.service, gm.store.clone(), gm.clone()).await?;
    let _ = gm.bus.set(bus);

    let for_buttons = gm.clone();
    tokio::spawn(async move {
        let watched = crate::notify::watch(|outcome| notes::on_outcome(&for_buttons, outcome)).await;
        if let Err(e) = watched {
            error!("notification buttons: {e}");
        }
    });

    match Login::load(&gm.state_dir) {
        Some(login) => *gm.login.lock().unwrap() = Some(login),
        None => gm.wait_for_sign_in(gm.store.meta("account").as_deref().unwrap_or_default()).await,
    }
    gm.set_state(State::Connecting, "").await;
    gm.connect().await?;
    gm.signed_in_as().await?;
    if let Err(e) = sync::look(&gm, Arrival::Found).await {
        warn!("first look at the inbox: {e:#}");
    }
    gm.set_state(State::Connected, "").await;
    if let Some(bus) = gm.bus.get() {
        bus.history("").await;
    }
    tokio::spawn(watch(gm.clone()));
    loop {
        tokio::select! {
            () = gm.changed.notified() => {}
            _ = tokio::signal::ctrl_c() => return Ok(()),
        }
        let Err(e) = sync::look(&gm, Arrival::Live).await else { continue };
        warn!("changes: {e:#}");
        if let Some(why) = e.downcast_ref::<Refused>() {
            gm.refused(why).await?;
            gm.set_state(State::Connected, "").await;
        }
    }
}
