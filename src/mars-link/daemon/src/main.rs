mod beacon_sockets;
mod bus;
mod connections;
mod hub;
mod link_task;
mod networks;
mod packet;
mod pairing_window;
mod ports;
mod readable_fd;
mod records_io;
mod store;

use std::env;
use std::path::PathBuf;

use anyhow::Context;
use tokio::sync::mpsc;

use crate::beacon_sockets::BeaconSockets;
use crate::bus::BUS_NAME;
use crate::bus::LinkService;
use crate::bus::OBJECT_PATH;
use crate::hub::Hub;
use crate::hub::HubEvent;
use crate::hub::HubParts;
use crate::networks::AddressEvents;
use crate::store::Store;

const EVENT_QUEUE: usize = 256;

fn main() -> anyhow::Result<()> {
    env_logger::Builder::from_env(env_logger::Env::default().default_filter_or("info")).init();
    let state_dir = state_dir()?;
    tokio::runtime::Builder::new_current_thread()
        .enable_all()
        .build()?
        .block_on(run(state_dir))
}

fn state_dir() -> anyhow::Result<PathBuf> {
    let mut arguments = env::args().skip(1);
    if let Some(flag) = arguments.next() {
        anyhow::ensure!(flag == "--state", "usage: mars-link [--state DIR]");
        return arguments
            .next()
            .map(PathBuf::from)
            .context("--state needs a folder");
    }
    if let Some(state_home) = env::var_os("XDG_STATE_HOME") {
        return Ok(PathBuf::from(state_home).join("mars-link"));
    }
    let home = env::var_os("HOME").context("HOME is not set")?;
    Ok(PathBuf::from(home).join(".local/state/mars-link"))
}

async fn run(state_dir: PathBuf) -> anyhow::Result<()> {
    let store = Store::open(state_dir)?;
    let identity = store.identity()?;
    let pairs = store.pairs()?;
    let (events, queue) = mpsc::channel(EVENT_QUEUE);
    let bus = zbus::connection::Builder::session()?
        .name(BUS_NAME)?
        .serve_at(
            OBJECT_PATH,
            LinkService {
                events: events.clone(),
            },
        )?
        .build()
        .await
        .context("claiming org.mars.Link on the session bus (is mars-link already running?)")?;
    let listener = ports::listen_in_link_ports()
        .await
        .context("no free TCP port in the link range")?;
    let link_port = listener.local_addr()?.port();
    log::info!("{} listening on TCP {link_port}", identity.public());
    let _listening = connections::spawn_listener(listener, events.clone());
    let _watching = tokio::spawn(forward_network_changes(events.clone()));
    let hub = Hub::new(HubParts {
        identity,
        store,
        pairs,
        link_port,
        beacon_sockets: BeaconSockets::open(events.clone())?,
        bus,
        events,
    });
    tokio::select! {
        () = hub.run(queue) => Ok(()),
        stopped = tokio::signal::ctrl_c() => Ok(stopped?),
    }
}

async fn forward_network_changes(events: mpsc::Sender<HubEvent>) {
    let watch = match AddressEvents::open() {
        Ok(watch) => watch,
        Err(error) => {
            log::error!("can't watch network addresses: {error}");
            return;
        }
    };
    while watch.changed().await.is_ok() {
        if events.send(HubEvent::NetworksChanged).await.is_err() {
            return;
        }
    }
}
