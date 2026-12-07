use std::collections::VecDeque;
use std::sync::{Arc, Mutex};
use std::time::Duration;

use futures_util::StreamExt;
use tokio::sync::Notify;
use zbus::Connection;
use zbus::fdo::DBusProxy;
use zbus::fdo::NameOwnerChangedStream;
use zbus::message::Header;
use zbus::object_server::SignalEmitter;
use zbus::zvariant::OwnedObjectPath;

pub const DEVICE_PATH: &str = "/net/reactivated/Fprint/Device/0";
const NAME: &str = "net.reactivated.Fprint";
const STATUS_AFTER: Duration = Duration::from_millis(50);

#[derive(Debug, zbus::DBusError)]
#[zbus(prefix = "net.reactivated.Fprint.Error")]
pub enum FprintError {
    #[zbus(error)]
    ZBus(zbus::Error),
    AlreadyInUse(String),
    ClaimDevice(String),
    PermissionDenied(String),
    NoEnrolledPrints(String),
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Refusal {
    InUse,
    Dismissed,
}

#[derive(Default)]
pub struct Reader {
    pub verify_outcomes: Mutex<VecDeque<&'static str>>,
    pub enrol_statuses: Mutex<VecDeque<(&'static str, bool)>>,
    pub enrolled: Mutex<Vec<String>>,
    pub claim_refusal: Mutex<Option<Refusal>>,
    pub ask_refusal: Mutex<Option<Refusal>>,
    pub stages: Mutex<i32>,
    pub held_claims: Mutex<Option<Arc<Notify>>>,
    pub held_asks: Mutex<Option<Arc<Notify>>>,
    pub held_answers: Mutex<Option<Arc<Notify>>>,
    pub stray_match: Mutex<bool>,
    holder: Mutex<Option<String>>,
    calls: Mutex<Vec<String>>,
}

impl Reader {
    #[must_use]
    pub fn with_prints(slots: &[&str]) -> Arc<Reader> {
        let reader = Reader {
            stages: Mutex::new(3),
            ..Reader::default()
        };
        *reader.enrolled.lock().unwrap() = slots.iter().map(ToString::to_string).collect();
        Arc::new(reader)
    }

    #[must_use]
    pub fn claimed(&self) -> bool {
        self.holder.lock().unwrap().is_some()
    }

    fn dropped_with(&self, gone: &str) {
        let mut holder = self.holder.lock().unwrap();
        if holder.as_deref() == Some(gone) {
            *holder = None;
            drop(holder);
            self.log("Dropped");
        }
    }

    #[must_use]
    pub fn calls(&self) -> Vec<String> {
        self.calls.lock().unwrap().clone()
    }

    fn log(&self, call: &str) {
        self.calls.lock().unwrap().push(call.to_string());
    }

    async fn held(hold: &Mutex<Option<Arc<Notify>>>) {
        let hold = hold.lock().unwrap().clone();
        if let Some(hold) = hold {
            hold.notified().await;
        }
    }

    fn held_by(&self, header: &Header<'_>) -> Result<(), FprintError> {
        let sender = header.sender().map(ToString::to_string);
        if sender.is_some() && *self.holder.lock().unwrap() == sender {
            return Ok(());
        }
        Err(FprintError::ClaimDevice("not claimed".into()))
    }

    async fn stray(&self, emitter: &SignalEmitter<'_>) {
        let stray = *self.stray_match.lock().unwrap();
        if stray {
            Device::verify_status(emitter, "verify-match", true)
                .await
                .unwrap();
        }
    }

    fn refused(refusal: Option<Refusal>) -> Result<(), FprintError> {
        match refusal {
            None => Ok(()),
            Some(Refusal::InUse) => Err(FprintError::AlreadyInUse("in use".into())),
            Some(Refusal::Dismissed) => Err(FprintError::PermissionDenied("dismissed".into())),
        }
    }
}

struct Manager {
    reader: Arc<Reader>,
}

#[zbus::interface(name = "net.reactivated.Fprint.Manager")]
impl Manager {
    fn get_default_device(&self) -> OwnedObjectPath {
        self.reader.log("GetDefaultDevice");
        OwnedObjectPath::try_from(DEVICE_PATH).unwrap()
    }
}

struct Device {
    reader: Arc<Reader>,
}

#[zbus::interface(name = "net.reactivated.Fprint.Device")]
#[expect(
    clippy::unused_self,
    clippy::needless_pass_by_value,
    reason = "zbus serves a fake's properties through &self and hands a method its header by value"
)]
impl Device {
    async fn claim(
        &self,
        user: String,
        #[zbus(header)] header: Header<'_>,
        #[zbus(connection)] connection: &Connection,
        #[zbus(signal_emitter)] emitter: SignalEmitter<'_>,
    ) -> Result<(), FprintError> {
        self.reader.log(&format!("Claim {user}"));
        Reader::held(&self.reader.held_claims).await;
        self.reader.stray(&emitter).await;
        Reader::refused(*self.reader.claim_refusal.lock().unwrap())?;
        let Some(sender) = header.sender().map(ToString::to_string) else {
            return Err(FprintError::ClaimDevice("no sender".into()));
        };
        {
            let mut holder = self.reader.holder.lock().unwrap();
            if holder.is_some() {
                return Err(FprintError::AlreadyInUse("claimed".into()));
            }
            *holder = Some(sender.clone());
        }
        let on_the_bus = DBusProxy::new(connection)
            .await?
            .name_has_owner(sender.as_str().try_into().unwrap())
            .await
            .map_err(zbus::Error::from)?;
        if !on_the_bus {
            self.reader.dropped_with(&sender);
        }
        Ok(())
    }

    fn release(&self, #[zbus(header)] header: Header<'_>) {
        self.reader.log("Release");
        let sender = header.sender().map(ToString::to_string);
        let mut holder = self.reader.holder.lock().unwrap();
        if *holder == sender {
            *holder = None;
        }
    }

    fn verify_stop(&self) {
        self.reader.log("VerifyStop");
    }

    fn enroll_stop(&self) {
        self.reader.log("EnrollStop");
    }

    fn list_enrolled_fingers(&self, user: &str) -> Result<Vec<String>, FprintError> {
        self.reader.log(&format!("ListEnrolledFingers {user}"));
        let enrolled = self.reader.enrolled.lock().unwrap().clone();
        if enrolled.is_empty() {
            return Err(FprintError::NoEnrolledPrints("none".into()));
        }
        Ok(enrolled)
    }

    async fn delete_enrolled_finger(
        &self,
        finger: String,
        #[zbus(header)] header: Header<'_>,
    ) -> Result<(), FprintError> {
        self.reader.log(&format!("DeleteEnrolledFinger {finger}"));
        self.reader.held_by(&header)?;
        Reader::held(&self.reader.held_asks).await;
        Reader::refused(*self.reader.ask_refusal.lock().unwrap())?;
        self.reader
            .enrolled
            .lock()
            .unwrap()
            .retain(|slot| slot.as_str() != finger);
        Reader::held(&self.reader.held_answers).await;
        Ok(())
    }

    fn delete_enrolled_fingers2(
        &self,
        #[zbus(header)] header: Header<'_>,
    ) -> Result<(), FprintError> {
        self.reader.log("DeleteEnrolledFingers2");
        self.reader.held_by(&header)?;
        Reader::refused(*self.reader.ask_refusal.lock().unwrap())?;
        self.reader.enrolled.lock().unwrap().clear();
        Ok(())
    }

    async fn verify_start(
        &self,
        finger: String,
        #[zbus(header)] header: Header<'_>,
        #[zbus(signal_emitter)] emitter: SignalEmitter<'_>,
    ) -> Result<(), FprintError> {
        self.reader.log(&format!("VerifyStart {finger}"));
        self.reader.held_by(&header)?;
        self.reader.stray(&emitter).await;
        let Some(outcome) = self.reader.verify_outcomes.lock().unwrap().pop_front() else {
            return Ok(());
        };
        let emitter = emitter.to_owned();
        tokio::spawn(async move {
            tokio::time::sleep(STATUS_AFTER).await;
            Device::verify_status(&emitter, outcome, true)
                .await
                .unwrap();
        });
        Ok(())
    }

    fn enroll_start(
        &self,
        finger: &str,
        #[zbus(header)] header: Header<'_>,
        #[zbus(signal_emitter)] emitter: SignalEmitter<'_>,
    ) -> Result<(), FprintError> {
        self.reader.log(&format!("EnrollStart {finger}"));
        self.reader.held_by(&header)?;
        Reader::refused(*self.reader.ask_refusal.lock().unwrap())?;
        let statuses: Vec<(&'static str, bool)> = self
            .reader
            .enrol_statuses
            .lock()
            .unwrap()
            .drain(..)
            .collect();
        let emitter = emitter.to_owned();
        let reader = Arc::clone(&self.reader);
        let finger = finger.to_string();
        tokio::spawn(async move {
            for (result, done) in statuses {
                tokio::time::sleep(STATUS_AFTER).await;
                if result == "enroll-completed" {
                    reader.enrolled.lock().unwrap().push(finger.clone());
                }
                Device::enroll_status(&emitter, result, done).await.unwrap();
            }
        });
        Ok(())
    }

    #[zbus(property, name = "scan-type")]
    fn scan_type(&self) -> String {
        "press".into()
    }

    #[zbus(property, name = "num-enroll-stages")]
    fn num_enroll_stages(&self) -> i32 {
        *self.reader.stages.lock().unwrap()
    }

    #[zbus(property, name = "finger-present")]
    fn finger_present(&self) -> bool {
        false
    }

    #[zbus(signal)]
    async fn verify_status(
        emitter: &SignalEmitter<'_>,
        result: &str,
        done: bool,
    ) -> zbus::Result<()>;

    #[zbus(signal)]
    async fn enroll_status(
        emitter: &SignalEmitter<'_>,
        result: &str,
        done: bool,
    ) -> zbus::Result<()>;
}

pub async fn serve(address: &str, reader: Arc<Reader>) -> Connection {
    *reader.holder.lock().unwrap() = None;
    let leavers = leavers(address).await;
    tokio::spawn(drop_claims_of(leavers, Arc::clone(&reader)));
    zbus::connection::Builder::address(address)
        .unwrap()
        .name(NAME)
        .unwrap()
        .serve_at(
            "/net/reactivated/Fprint/Manager",
            Manager {
                reader: Arc::clone(&reader),
            },
        )
        .unwrap()
        .serve_at(DEVICE_PATH, Device { reader })
        .unwrap()
        .build()
        .await
        .unwrap()
}

pub async fn leave(fprintd: Connection) {
    fprintd.release_name(NAME).await.unwrap();
    fprintd.close().await.unwrap();
}

async fn leavers(address: &str) -> NameOwnerChangedStream {
    let watcher = zbus::connection::Builder::address(address)
        .unwrap()
        .build()
        .await
        .unwrap();
    DBusProxy::new(&watcher)
        .await
        .unwrap()
        .receive_name_owner_changed()
        .await
        .unwrap()
}

async fn drop_claims_of(mut leavers: NameOwnerChangedStream, reader: Arc<Reader>) {
    while let Some(change) = leavers.next().await {
        let Ok(args) = change.args() else {
            continue;
        };
        if args.new_owner().is_none() {
            reader.dropped_with(args.name().as_str());
        }
    }
}
