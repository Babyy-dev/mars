use std::net::IpAddr;
use std::net::SocketAddr;

use mars_link_proto::Identity;
use mars_link_proto::Joining;
use mars_link_proto::Paired;
use mars_link_proto::PairingCode;
use mars_link_proto::RecordReader;
use tokio::net::TcpStream;
use tokio::sync::oneshot;
use tokio::time;

use super::DeviceView;
use super::Hub;
use super::HubEvent;
use crate::networks::LocalNetwork;
use crate::pairing_window::PAIRING_OPEN_FOR;
use crate::records_io::HANDSHAKE_TIMEOUT;
use crate::records_io::read_record;
use crate::records_io::write_record;
use crate::store::Group;

#[derive(Debug, thiserror::Error)]
pub enum JoinFailed {
    #[error("none of the code's addresses answered")]
    Unreachable,
    #[error("the pairing was declined, timed out, or the code is no longer open")]
    Refused,
}

pub(crate) struct Joined {
    outcome: Result<(Paired, SocketAddr), JoinFailed>,
    group: Option<Group>,
    reply: oneshot::Sender<Result<DeviceView, JoinFailed>>,
}

struct Attempt {
    identity: Identity,
    code: PairingCode,
    name: String,
    description: Vec<u8>,
}

impl Hub {
    pub(super) fn join(
        &mut self,
        code: PairingCode,
        description: Vec<u8>,
        reply: oneshot::Sender<Result<DeviceView, JoinFailed>>,
    ) {
        self.refresh_networks();
        let mut code = code;
        code.addresses
            .sort_by_key(|address| !on_any(&self.networks, address.ip()));
        let group = code.group.take().map(Group::from);
        let attempt = Attempt {
            identity: Identity::from_private(*self.identity.private_bytes()),
            code,
            name: self.name.clone(),
            description,
        };
        let events = self.events.clone();
        tokio::spawn(async move {
            let outcome = attempt.run().await;
            events
                .send(HubEvent::Joined(Joined {
                    outcome,
                    group,
                    reply,
                }))
                .await
                .ok();
        });
    }

    pub(super) fn on_joined(&mut self, joined: Joined) {
        let answer = joined.outcome.map(|(paired, address)| {
            self.add_pair(paired, address.ip(), joined.group);
            let pair = self
                .pairs
                .last()
                .expect("add_pair pushes the new pair last");
            self.view(pair)
        });
        joined.reply.send(answer).ok();
    }
}

impl Attempt {
    async fn run(self) -> Result<(Paired, SocketAddr), JoinFailed> {
        for &address in &self.code.addresses {
            let connecting = time::timeout(HANDSHAKE_TIMEOUT, TcpStream::connect(address)).await;
            let Ok(Ok(stream)) = connecting else {
                log::debug!("pairing address {address} did not answer");
                continue;
            };
            return self
                .exchange(stream)
                .await
                .map(|paired| (paired, address))
                .ok_or(JoinFailed::Refused);
        }
        Err(JoinFailed::Unreachable)
    }

    async fn exchange(&self, mut stream: TcpStream) -> Option<Paired> {
        let (joining, hello) =
            Joining::start_described(&self.identity, &self.code, &self.name, &self.description);
        write_record(&mut stream, &hello).await.ok()?;
        let mut records = RecordReader::default();
        let reply = time::timeout(PAIRING_OPEN_FOR, read_record(&mut stream, &mut records))
            .await
            .ok()?
            .ok()?;
        joining.finish(&reply).ok()
    }
}

fn on_any(networks: &[LocalNetwork], address: IpAddr) -> bool {
    let IpAddr::V4(address) = address else {
        return false;
    };
    networks.iter().any(|network| network.contains(address))
}
