use std::collections::HashMap;
use std::collections::HashSet;
use std::io;
use std::net::Ipv4Addr;
use std::net::SocketAddr;

use socket2::Domain;
use socket2::Protocol;
use socket2::Socket;
use socket2::Type;
use tokio::net::UdpSocket;
use tokio::sync::mpsc;
use tokio::task::JoinHandle;

use crate::hub::HubEvent;

const LARGEST_BEACON_LEN: usize = 512;

pub(crate) struct BeaconSockets {
    sender: UdpSocket,
    listeners: HashMap<u16, JoinHandle<()>>,
    events: mpsc::Sender<HubEvent>,
}

impl BeaconSockets {
    pub(crate) fn open(events: mpsc::Sender<HubEvent>) -> io::Result<Self> {
        Ok(Self {
            sender: udp_socket(0)?,
            listeners: HashMap::new(),
            events,
        })
    }

    pub(crate) fn listen_on(&mut self, ports: &HashSet<u16>) {
        self.listeners.retain(|port, listener| {
            let wanted = ports.contains(port);
            if !wanted {
                listener.abort();
            }
            wanted
        });
        for &port in ports {
            if self.listeners.contains_key(&port) {
                continue;
            }
            match udp_socket(port) {
                Ok(socket) => {
                    let listener = tokio::spawn(forward_beacons(socket, self.events.clone()));
                    self.listeners.insert(port, listener);
                }
                Err(error) => log::warn!("can't listen for beacons on UDP {port}: {error}"),
            }
        }
    }

    pub(crate) fn send_if_possible(&self, datagram: &[u8], to: SocketAddr) {
        if let Err(error) = self.sender.try_send_to(datagram, to) {
            log::debug!("beacon to {to} not sent: {error}");
        }
    }
}

impl Drop for BeaconSockets {
    fn drop(&mut self) {
        for listener in self.listeners.values() {
            listener.abort();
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

async fn forward_beacons(socket: UdpSocket, events: mpsc::Sender<HubEvent>) {
    let mut buffer = vec![0; LARGEST_BEACON_LEN];
    while let Ok((length, from)) = socket.recv_from(&mut buffer).await {
        let event = HubEvent::Datagram {
            bytes: buffer[..length].to_vec(),
            from,
        };
        if events.send(event).await.is_err() {
            return;
        }
    }
}
