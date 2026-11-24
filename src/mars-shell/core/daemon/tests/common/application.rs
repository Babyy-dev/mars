use std::collections::HashMap;
use std::sync::{Arc, Mutex};

use tokio::runtime::Runtime;
use zbus::Connection;
use zbus::zvariant::OwnedValue;

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Called {
    Activate,
    Open(Vec<String>),
    ActivateAction(String),
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct AppCall {
    pub called: Called,
    pub activation_token: Option<String>,
    pub startup_id: Option<String>,
}

type PlatformData = HashMap<String, OwnedValue>;

struct Application(Arc<Mutex<Vec<AppCall>>>);

fn text_of(platform_data: &PlatformData, key: &str) -> Option<String> {
    platform_data
        .get(key)
        .map(|value| String::try_from(value.try_clone().unwrap()).unwrap())
}

impl Application {
    fn record(&self, called: Called, platform_data: &PlatformData) {
        self.0.lock().unwrap().push(AppCall {
            called,
            activation_token: text_of(platform_data, "activation-token"),
            startup_id: text_of(platform_data, "desktop-startup-id"),
        });
    }
}

#[expect(
    clippy::needless_pass_by_value,
    reason = "zbus's interface macro hands the fake owned arguments"
)]
#[zbus::interface(name = "org.freedesktop.Application")]
impl Application {
    fn activate(&self, platform_data: PlatformData) {
        self.record(Called::Activate, &platform_data);
    }

    fn open(&self, uris: Vec<String>, platform_data: PlatformData) {
        self.record(Called::Open(uris), &platform_data);
    }

    fn activate_action(
        &self,
        action_name: String,
        parameter: Vec<OwnedValue>,
        platform_data: PlatformData,
    ) {
        assert!(parameter.is_empty(), "{parameter:?}");
        self.record(Called::ActivateAction(action_name), &platform_data);
    }
}

pub struct FakeApplication {
    calls: Arc<Mutex<Vec<AppCall>>>,
    _connection: Connection,
    _runtime: Runtime,
}

impl FakeApplication {
    #[must_use]
    pub fn start(address: &str, bus_name: &str, path: &str) -> FakeApplication {
        let runtime = tokio::runtime::Builder::new_multi_thread()
            .worker_threads(1)
            .enable_all()
            .build()
            .unwrap();
        let calls: Arc<Mutex<Vec<AppCall>>> = Arc::default();
        let application = Application(Arc::clone(&calls));
        let connection = runtime.block_on(async {
            zbus::connection::Builder::address(address)
                .unwrap()
                .name(bus_name.to_string())
                .unwrap()
                .serve_at(path.to_string(), application)
                .unwrap()
                .build()
                .await
                .unwrap()
        });
        FakeApplication {
            calls,
            _connection: connection,
            _runtime: runtime,
        }
    }

    #[must_use]
    pub fn calls(&self) -> Vec<AppCall> {
        self.calls.lock().unwrap().clone()
    }
}
