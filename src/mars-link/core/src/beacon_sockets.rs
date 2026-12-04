use std::collections::HashMap;
use std::collections::HashSet;
use std::io;
use std::net::Ipv4Addr;
use std::net::SocketAddr;
use std::sync::Arc;
use std::time::Duration;

use mars_link_proto::Beacon;
use mars_link_proto::BeaconKey;
use socket2::Domain;
use socket2::Protocol;
use socket2::Socket;
use socket2::Type;
use tokio::net::UdpSocket;
use tokio::sync::mpsc;
use tokio::task::JoinHandle;
use tokio::time;

use crate::hub::HubEvent;

const LARGEST_BEACON_LEN: usize = 512;
const SWEEP_TIME: Duration = Duration::from_secs(1);
const SWEEP_STEPS: u32 = 50;

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) enum Heard {
    OnSender,
    OnListener(u16),
}

pub(crate) enum Sweeping {
    Sealed(Vec<u8>),
    AddressedTo(Arc<BeaconKey>, Beacon),
}

impl Sweeping {
    fn for_host(&self, host: Ipv4Addr) -> Vec<u8> {
        match self {
            Self::Sealed(datagram) => datagram.clone(),
            Self::AddressedTo(key, beacon) => key.seal_to(*beacon, host.into()),
        }
    }
}

struct Listener {
    socket: Arc<UdpSocket>,
    forwarder: JoinHandle<()>,
}

pub(crate) struct BeaconSockets {
    sender: Arc<UdpSocket>,
    sender_forwarder: JoinHandle<()>,
    listeners: HashMap<u16, Listener>,
    sweep: Option<JoinHandle<()>>,
    events: mpsc::Sender<HubEvent>,
}

impl BeaconSockets {
    pub(crate) fn open(events: mpsc::Sender<HubEvent>) -> io::Result<Self> {
        let sender = Arc::new(udp_socket(0)?);
        let sender_forwarder = tokio::spawn(forward_beacons(
            Arc::clone(&sender),
            Heard::OnSender,
            events.clone(),
        ));
        Ok(Self {
            sender,
            sender_forwarder,
            listeners: HashMap::new(),
            sweep: None,
            events,
        })
    }

    pub(crate) fn listen_on(&mut self, ports: &HashSet<u16>) {
        self.listeners.retain(|port, listener| {
            let wanted = ports.contains(port);
            if !wanted {
                listener.forwarder.abort();
            }
            wanted
        });
        for &port in ports {
            if self.listeners.contains_key(&port) {
                continue;
            }
            match udp_socket(port) {
                Ok(socket) => {
                    let socket = Arc::new(socket);
                    let forwarder = tokio::spawn(forward_beacons(
                        Arc::clone(&socket),
                        Heard::OnListener(port),
                        self.events.clone(),
                    ));
                    self.listeners.insert(port, Listener { socket, forwarder });
                }
                Err(error) => log::warn!("can't listen for beacons on UDP {port}: {error}"),
            }
        }
    }

    pub(crate) fn send_if_possible(&self, datagram: &[u8], to: SocketAddr) {
        send_from(&self.sender, datagram, to);
    }

    pub(crate) fn reply(&self, heard: Heard, datagram: &[u8], to: SocketAddr) {
        let socket = match heard {
            Heard::OnSender => Some(&self.sender),
            Heard::OnListener(port) => self.listeners.get(&port).map(|listener| &listener.socket),
        };
        match socket {
            Some(socket) => send_from(socket, datagram, to),
            None => log::debug!("answer to {to} not sent: no longer listening there"),
        }
    }

    pub(crate) fn sweep(&mut self, datagrams: Vec<(Sweeping, u16)>, hosts: Vec<Ipv4Addr>) {
        if let Some(previous) = self.sweep.take() {
            previous.abort();
        }
        let count = datagrams.len() * hosts.len();
        if count == 0 {
            return;
        }
        let sender = Arc::clone(&self.sender);
        let datagrams = Arc::new(datagrams);
        let targets = hosts.into_iter().flat_map(move |host| {
            let datagrams = Arc::clone(&datagrams);
            (0..datagrams.len()).map(move |index| {
                let (sweeping, port) = &datagrams[index];
                (sweeping.for_host(host), SocketAddr::from((host, *port)))
            })
        });
        self.sweep = Some(tokio::spawn(paced(
            targets,
            count,
            move |(datagram, to)| send_from(&sender, &datagram, to),
        )));
    }
}

impl Drop for BeaconSockets {
    fn drop(&mut self) {
        self.sender_forwarder.abort();
        for listener in self.listeners.values() {
            listener.forwarder.abort();
        }
        if let Some(sweep) = &self.sweep {
            sweep.abort();
        }
    }
}

fn send_from(socket: &UdpSocket, datagram: &[u8], to: SocketAddr) {
    if let Err(error) = socket.try_send_to(datagram, to) {
        log::debug!("beacon to {to} not sent: {error}");
    }
}

async fn paced<T>(items: impl Iterator<Item = T>, count: usize, mut send: impl FnMut(T)) {
    let per_step = count.div_ceil(SWEEP_STEPS as usize).max(1);
    let step_count = u32::try_from(count.div_ceil(per_step))
        .unwrap_or(SWEEP_STEPS)
        .max(1);
    let mut items = items.peekable();
    let mut steps = time::interval(SWEEP_TIME / step_count);
    while items.peek().is_some() {
        steps.tick().await;
        for item in items.by_ref().take(per_step) {
            send(item);
        }
    }
}

fn udp_socket(port: u16) -> io::Result<UdpSocket> {
    let socket = Socket::new(Domain::IPV4, Type::DGRAM, Some(Protocol::UDP))?;
    socket.set_reuse_address(true)?;
    socket.set_broadcast(true)?;
    socket.set_nonblocking(true)?;
    socket.bind(&SocketAddr::from((Ipv4Addr::UNSPECIFIED, port)).into())?;
    UdpSocket::from_std(socket.into())
}

async fn forward_beacons(socket: Arc<UdpSocket>, heard: Heard, events: mpsc::Sender<HubEvent>) {
    let mut buffer = vec![0; LARGEST_BEACON_LEN];
    while let Ok((length, from)) = socket.recv_from(&mut buffer).await {
        let event = HubEvent::Datagram {
            bytes: buffer[..length].to_vec(),
            from,
            heard,
        };
        if events.send(event).await.is_err() {
            return;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[tokio::test(start_paused = true)]
    async fn a_sweep_is_spread_over_about_a_second() {
        let mut sent_at = Vec::new();
        let start = time::Instant::now();
        paced(0..254, 254, |_| sent_at.push(time::Instant::now() - start)).await;
        assert_eq!(sent_at.len(), 254);
        let last = *sent_at.last().unwrap();
        assert!(last >= Duration::from_millis(900), "{last:?}");
        assert!(last < SWEEP_TIME, "{last:?}");
        let in_first_tenth = sent_at
            .iter()
            .filter(|&&at| at < Duration::from_millis(100))
            .count();
        assert!(in_first_tenth <= 40, "{in_first_tenth}");
    }

    #[tokio::test(start_paused = true)]
    async fn a_short_sweep_goes_one_step_at_a_time() {
        let mut sent = 0;
        let start = time::Instant::now();
        paced(0..3, 3, |_| sent += 1).await;
        assert_eq!(sent, 3);
        let took = time::Instant::now() - start;
        let expected = SWEEP_TIME / 3 * 2;
        assert!(
            took.abs_diff(expected) <= Duration::from_millis(1),
            "{took:?}"
        );
    }

    #[tokio::test]
    async fn an_answer_goes_back_from_the_socket_the_beacon_was_heard_on() {
        let (events, mut heard) = mpsc::channel(8);
        let mut answering = BeaconSockets::open(events.clone()).unwrap();
        let port = free_udp_port();
        answering.listen_on(&HashSet::from([port]));
        let asking = BeaconSockets::open(events).unwrap();
        time::sleep(Duration::from_millis(50)).await;
        asking.send_if_possible(b"announce", SocketAddr::from((Ipv4Addr::LOCALHOST, port)));
        let (bytes, from, on) = next_datagram(&mut heard).await;
        assert_eq!(
            (bytes.as_slice(), on),
            (&b"announce"[..], Heard::OnListener(port))
        );
        answering.reply(on, b"answer", from);
        let (bytes, back_from, on) = next_datagram(&mut heard).await;
        assert_eq!((bytes.as_slice(), on), (&b"answer"[..], Heard::OnSender));
        assert_eq!(back_from.port(), port);
    }

    fn free_udp_port() -> u16 {
        std::net::UdpSocket::bind((Ipv4Addr::LOCALHOST, 0))
            .unwrap()
            .local_addr()
            .unwrap()
            .port()
    }

    async fn next_datagram(events: &mut mpsc::Receiver<HubEvent>) -> (Vec<u8>, SocketAddr, Heard) {
        let event = time::timeout(Duration::from_secs(5), events.recv())
            .await
            .expect("a datagram in time")
            .expect("the channel is open");
        let HubEvent::Datagram { bytes, from, heard } = event else {
            panic!("not a datagram");
        };
        (bytes, from, heard)
    }
}
