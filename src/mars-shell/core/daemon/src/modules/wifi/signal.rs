#![expect(
    clippy::used_underscore_binding,
    reason = "zbus's interface macro passes on the arguments an agent method ignores"
)]

use std::collections::HashMap;
use std::time::Duration;

use tokio::sync::mpsc::{self, UnboundedReceiver, UnboundedSender};
use zbus::zvariant::{ObjectPath, OwnedObjectPath};

use super::{Watcher, view};
use crate::util::bus_call::{self, Target};
use crate::util::send_if_listening;

pub(super) const SIGNAL_AGENT_PATH: &str = "/com/marslinux/shell/bar_signal";
pub(super) const SIGNAL_FLOORS_DBM: [i16; 4] = [-60, -67, -74, -81];
const REGISTER_WITHIN: Duration = Duration::from_secs(5);

pub(super) enum SignalNews {
    Level { station: String, level: u8 },
    Released,
    NotRegistered,
}

pub(super) struct SignalAgent {
    pub news: UnboundedSender<SignalNews>,
}

#[must_use]
pub(super) fn bars_at(level: u8) -> usize {
    SIGNAL_FLOORS_DBM.len().saturating_sub(usize::from(level))
}

impl SignalAgent {
    fn tell(&self, news: SignalNews) {
        if self.news.send(news).is_err() {
            log::debug!("wifi: a signal level came while the module restarts");
        }
    }
}

#[zbus::interface(name = "net.connman.iwd.SignalLevelAgent")]
impl SignalAgent {
    fn release(&self, _agent: OwnedObjectPath) {
        self.tell(SignalNews::Released);
    }

    #[expect(
        clippy::needless_pass_by_value,
        reason = "zbus hands a method its arguments owned"
    )]
    fn changed(&self, station: OwnedObjectPath, level: u8) {
        let station = station.to_string();
        self.tell(SignalNews::Level { station, level });
    }
}

pub(super) struct SignalLevels {
    pub news: UnboundedReceiver<SignalNews>,
    sender: UnboundedSender<SignalNews>,
    bars_by_station: HashMap<String, usize>,
    registered_for: Option<String>,
}

impl SignalLevels {
    pub(super) fn new() -> SignalLevels {
        let (sender, news) = mpsc::unbounded_channel();
        SignalLevels {
            news,
            sender,
            bars_by_station: HashMap::new(),
            registered_for: None,
        }
    }

    pub(super) fn agent(&self) -> SignalAgent {
        SignalAgent {
            news: self.sender.clone(),
        }
    }

    pub(super) fn bars_by_station(&self) -> &HashMap<String, usize> {
        &self.bars_by_station
    }

    pub(super) fn forget_registration(&mut self) {
        self.registered_for = None;
    }
}

impl Watcher {
    pub(super) fn follow_signal_of(&mut self, read: &view::Read) {
        if !self.ctx.opts.may_act(self.ctx.id) || !view::joined_states(&read.state) {
            return;
        }
        let Some(station) = read.device.clone() else {
            return;
        };
        if self.signal.registered_for.as_deref() == Some(station.as_str()) {
            return;
        }
        self.signal.registered_for = Some(station.clone());
        let conn = self.conn.clone();
        let news = self.signal.sender.clone();
        self.ctx.spawn(async move {
            let target = Target {
                service: view::IWD,
                path: &station,
                interface: view::STATION,
            };
            let agent = ObjectPath::from_static_str_unchecked(SIGNAL_AGENT_PATH);
            let body = (agent, SIGNAL_FLOORS_DBM.to_vec());
            let registered = bus_call::call(
                &conn,
                &target,
                "RegisterSignalLevelAgent",
                &body,
                REGISTER_WITHIN,
            )
            .await;
            match registered {
                Err(error) if error.short_name() != "AlreadyExists" => {
                    log::warn!("wifi: no signal level agent: {error}");
                    send_if_listening(&news, SignalNews::NotRegistered);
                }
                Ok(()) | Err(_) => {}
            }
        });
    }

    pub(super) async fn signal_heard(&mut self, news: SignalNews) {
        match news {
            SignalNews::Level { station, level } => {
                self.signal.bars_by_station.insert(station, bars_at(level));
                self.publish().await;
            }
            SignalNews::Released | SignalNews::NotRegistered => self.signal.forget_registration(),
        }
    }
}
