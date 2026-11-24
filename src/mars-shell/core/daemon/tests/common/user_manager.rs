#![expect(
    clippy::used_underscore_binding,
    reason = "zbus's interface macro passes on the fake's arguments it ignores"
)]

use std::collections::{HashMap, HashSet};
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, AtomicU32, Ordering};
use std::sync::{Arc, Mutex};

use rustix::process::{Pid, Signal};
use tokio::runtime::Runtime;
use zbus::Connection;
use zbus::object_server::SignalEmitter;
use zbus::zvariant::{ObjectPath, OwnedObjectPath, OwnedValue};

use super::{Bus, BusKind, LONG_WAIT, eventually};

pub const REFUSED: &str = "refused";
const MANAGER_PATH: &str = "/org/freedesktop/systemd1";
const UNIT_PATH: &str = "/org/freedesktop/systemd1/unit/fake";

#[derive(Clone, Debug)]
pub struct ScopeStart {
    pub unit: String,
    pub slice: String,
    pub description: String,
    pub source_path: Option<String>,
    pub pid: u32,
    pub exe_while_held: PathBuf,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ScopeStop {
    pub unit: String,
    pub mode: String,
}

#[derive(Default)]
struct Scopes {
    started: Mutex<Vec<ScopeStart>>,
    refused_pids: Mutex<Vec<u32>>,
    stops: Mutex<Vec<ScopeStop>>,
    gone: Mutex<HashSet<String>>,
    jobs: AtomicU32,
    subscribed: AtomicBool,
}

#[derive(Debug, zbus::DBusError)]
#[zbus(prefix = "org.freedesktop.systemd1")]
enum UnitError {
    #[zbus(error)]
    ZBus(zbus::Error),
    NoSuchUnit(String),
}

impl Scopes {
    fn next_job(&self) -> (u32, OwnedObjectPath) {
        let id = self.jobs.fetch_add(1, Ordering::Relaxed) + 1;
        let job = OwnedObjectPath::try_from(format!("/org/freedesktop/systemd1/job/{id}")).unwrap();
        (id, job)
    }

    fn live_pid_of(&self, unit: &str) -> Option<u32> {
        if self.gone.lock().unwrap().contains(unit) {
            return None;
        }
        let started = self.started.lock().unwrap();
        started
            .iter()
            .find(|scope| scope.unit == unit)
            .map(|scope| scope.pid)
    }
}

struct Manager(Arc<Scopes>);

fn unit_path() -> ObjectPath<'static> {
    ObjectPath::from_static_str_unchecked(UNIT_PATH)
}

async fn started_as_systemd_tells(
    emitter: &SignalEmitter<'_>,
    unit: &str,
    job: (u32, OwnedObjectPath),
) -> zbus::Result<()> {
    Manager::unit_new(emitter, unit, unit_path()).await?;
    Manager::job_removed(emitter, job.0, job.1.as_ref(), unit, "done").await
}

fn text_of(properties: &HashMap<String, OwnedValue>, name: &str) -> Option<String> {
    properties
        .get(name)
        .map(|value| String::try_from(value.try_clone().unwrap()).unwrap())
}

#[zbus::interface(name = "org.freedesktop.systemd1.Manager")]
impl Manager {
    #[expect(
        clippy::too_many_arguments,
        reason = "StartTransientUnit's signature is systemd's, plus the emitter zbus passes"
    )]
    async fn start_transient_unit(
        &self,
        #[zbus(signal_emitter)] emitter: SignalEmitter<'_>,
        name: String,
        _mode: String,
        properties: Vec<(String, OwnedValue)>,
        _auxiliary: Vec<(String, Vec<(String, OwnedValue)>)>,
    ) -> zbus::fdo::Result<OwnedObjectPath> {
        let properties: HashMap<String, OwnedValue> = properties.into_iter().collect();
        let pids: Vec<u32> = Vec::try_from(properties["PIDs"].try_clone().unwrap()).unwrap();
        let pid = pids[0];
        if name.contains(REFUSED) {
            self.0.refused_pids.lock().unwrap().push(pid);
            return Err(zbus::fdo::Error::Failed(format!("{name} refused")));
        }
        self.0.started.lock().unwrap().push(ScopeStart {
            unit: name.clone(),
            slice: text_of(&properties, "Slice").unwrap(),
            description: text_of(&properties, "Description").unwrap(),
            source_path: text_of(&properties, "SourcePath"),
            pid,
            exe_while_held: std::fs::read_link(format!("/proc/{pid}/exe")).unwrap(),
        });
        let job = self.0.next_job();
        started_as_systemd_tells(&emitter, &name, job.clone()).await?;
        Ok(job.1)
    }

    fn subscribe(&self) {
        self.0.subscribed.store(true, Ordering::Relaxed);
    }

    fn get_unit_processes(&self, name: &str) -> Result<Vec<(String, u32, String)>, UnitError> {
        let Some(pid) = self.0.live_pid_of(name) else {
            return Err(UnitError::NoSuchUnit(format!("Unit {name} not loaded.")));
        };
        Ok(vec![(format!("/app.slice/{name}"), pid, String::new())])
    }

    fn stop_unit(&self, name: String, mode: String) -> Result<OwnedObjectPath, UnitError> {
        self.0.stops.lock().unwrap().push(ScopeStop {
            unit: name.clone(),
            mode,
        });
        let Some(pid) = self.0.live_pid_of(&name) else {
            return Err(UnitError::NoSuchUnit(format!("Unit {name} not loaded.")));
        };
        self.0.gone.lock().unwrap().insert(name);
        let pid = Pid::from_raw(pid.cast_signed()).unwrap();
        rustix::process::kill_process(pid, Signal::TERM).ok();
        Ok(self.0.next_job().1)
    }

    #[zbus(signal)]
    async fn unit_new(
        emitter: &SignalEmitter<'_>,
        unit: &str,
        path: ObjectPath<'_>,
    ) -> zbus::Result<()>;

    #[zbus(signal)]
    async fn job_removed(
        emitter: &SignalEmitter<'_>,
        id: u32,
        job: ObjectPath<'_>,
        unit: &str,
        result: &str,
    ) -> zbus::Result<()>;
}

async fn serve_user_manager(address: &str, scopes: Arc<Scopes>) -> Connection {
    zbus::connection::Builder::address(address)
        .unwrap()
        .name("org.freedesktop.systemd1")
        .unwrap()
        .serve_at(MANAGER_PATH, Manager(scopes))
        .unwrap()
        .build()
        .await
        .unwrap()
}

fn runtime() -> Runtime {
    tokio::runtime::Builder::new_multi_thread()
        .worker_threads(1)
        .enable_all()
        .build()
        .unwrap()
}

pub struct FakeUserManager {
    scopes: Arc<Scopes>,
    connection: Connection,
    runtime: Runtime,
    bus: Bus,
}

impl FakeUserManager {
    #[must_use]
    pub fn start() -> FakeUserManager {
        let bus = Bus::start(BusKind::Session);
        let runtime = runtime();
        let scopes: Arc<Scopes> = Arc::default();
        let connection = runtime.block_on(serve_user_manager(&bus.address, Arc::clone(&scopes)));
        FakeUserManager {
            scopes,
            connection,
            runtime,
            bus,
        }
    }

    #[must_use]
    pub fn address(&self) -> &str {
        &self.bus.address
    }

    #[must_use]
    pub fn scopes(&self) -> Vec<ScopeStart> {
        self.scopes.started.lock().unwrap().clone()
    }

    #[must_use]
    pub fn stops(&self) -> Vec<ScopeStop> {
        self.scopes.stops.lock().unwrap().clone()
    }

    pub fn wait_for_a_subscriber(&self) {
        eventually(LONG_WAIT, || self.scopes.subscribed.load(Ordering::Relaxed));
    }

    pub fn start_scope_elsewhere(&self, unit: &str, pid: u32) {
        self.wait_for_a_subscriber();
        self.scopes.started.lock().unwrap().push(ScopeStart {
            unit: unit.to_string(),
            slice: "app.slice".into(),
            description: unit.to_string(),
            source_path: None,
            pid,
            exe_while_held: std::fs::read_link(format!("/proc/{pid}/exe")).unwrap(),
        });
        let job = self.scopes.next_job();
        self.runtime.block_on(async {
            let manager = self
                .connection
                .object_server()
                .interface::<_, Manager>(MANAGER_PATH)
                .await
                .unwrap();
            started_as_systemd_tells(manager.signal_emitter(), unit, job)
                .await
                .unwrap();
        });
    }

    pub fn collect(&self, unit: &str) {
        self.scopes.gone.lock().unwrap().insert(unit.to_string());
    }

    #[must_use]
    pub fn refused_pids(&self) -> Vec<u32> {
        self.scopes.refused_pids.lock().unwrap().clone()
    }
}
