use std::net::SocketAddr;
use std::time::Duration;
use std::time::Instant;
use std::time::SystemTime;

use mars_link_proto::Dialing;
use mars_link_proto::KnownPeer;
use mars_link_proto::PublicKey;
use mars_link_proto::RecordReader;
use mars_link_proto::Session;
use mars_link_proto::answer;
use tokio::net::TcpStream;

use super::Hub;
use crate::bus::LinkService;
use crate::connections::Dial;
use crate::connections::Dialed;
use crate::connections::spawn_dial;
use crate::link_task::Link;
use crate::link_task::LinkId;
use crate::link_task::LinkStart;
use crate::link_task::Side;
use crate::packet::PING;
use crate::packet::Packet;

const REKEY_RETRY: Duration = Duration::from_mins(1);

pub(super) struct NewLink {
    pub(super) peer: PublicKey,
    pub(super) side: Side,
    pub(super) address: SocketAddr,
    pub(super) stream: TcpStream,
    pub(super) records: RecordReader,
    pub(super) session: Session,
    pub(super) first_record: Option<Vec<u8>>,
}

impl Hub {
    pub(super) fn dial(&mut self, peer: PublicKey, address: SocketAddr) {
        let Some(pair) = self.pairs.iter().find(|pair| pair.key == peer) else {
            return;
        };
        if !self.dialing.insert(peer) {
            return;
        }
        let (dialing, initiation) =
            Dialing::start(&self.identity, &peer, &pair.secret, SystemTime::now());
        let dial = Dial {
            peer,
            address,
            dialing,
            initiation,
        };
        spawn_dial(dial, self.events.clone());
    }

    pub(super) async fn on_initiation(
        &mut self,
        stream: TcpStream,
        records: RecordReader,
        from: SocketAddr,
        initiation: &[u8],
    ) {
        let known: Vec<KnownPeer<'_>> = self
            .pairs
            .iter()
            .map(|pair| KnownPeer {
                key: pair.key,
                secret: &pair.secret,
                last_accepted: pair.last_accepted,
            })
            .collect();
        let answered = match answer(&self.identity, &known, initiation) {
            Ok(answered) => answered,
            Err(error) => {
                log::debug!("refused a link from {from}: {error}");
                return;
            }
        };
        if let Some(pair) = self.pairs.iter_mut().find(|pair| pair.key == answered.peer) {
            pair.last_accepted = Some(answered.sent_at);
            pair.last_address = Some(from.ip());
        }
        self.save_pairs();
        let link = NewLink {
            peer: answered.peer,
            side: Side::Answerer,
            address: from,
            stream,
            records,
            session: answered.session,
            first_record: Some(answered.reply),
        };
        self.install_link(link).await;
    }

    pub(super) async fn on_dialed(&mut self, dialed: Dialed) {
        let Dialed {
            peer,
            address,
            stream,
            records,
            session,
        } = dialed;
        self.dialing.remove(&peer);
        let Some(pair) = self.pairs.iter_mut().find(|pair| pair.key == peer) else {
            return;
        };
        pair.last_address = Some(address.ip());
        self.save_pairs();
        let link = NewLink {
            peer,
            side: Side::Dialer,
            address,
            stream,
            records,
            session,
            first_record: None,
        };
        self.install_link(link).await;
    }

    async fn install_link(&mut self, link: NewLink) {
        self.next_link_id += 1;
        let start = LinkStart {
            id: LinkId(self.next_link_id),
            peer: link.peer,
            side: link.side,
            address: link.address,
            stream: link.stream,
            records: link.records,
            session: link.session,
            first_record: link.first_record,
        };
        log::info!(
            "linked to {} at {} as {:?}",
            link.peer,
            link.address,
            link.side
        );
        self.links
            .insert(link.peer, Link::spawn(start, self.events.clone()));
        self.emit(|emitter| async move { LinkService::devices_changed(&emitter).await })
            .await;
    }

    pub(super) async fn on_link_closed(&mut self, peer: PublicKey, id: LinkId) {
        if !self.links.get(&peer).is_some_and(|link| link.id == id) {
            return;
        }
        self.links.remove(&peer);
        self.announcing.restart();
        self.emit(|emitter| async move { LinkService::devices_changed(&emitter).await })
            .await;
    }

    pub(super) fn next_rekey_at(&self) -> Option<Instant> {
        self.links
            .values()
            .filter(|link| link.side == Side::Dialer)
            .map(|link| link.rekey_at)
            .min()
    }

    pub(super) fn rekey_due_links(&mut self, now: Instant) {
        let due: Vec<(PublicKey, SocketAddr)> = self
            .links
            .iter_mut()
            .filter(|(_, link)| link.side == Side::Dialer && link.rekey_at <= now)
            .map(|(peer, link)| {
                link.rekey_at = now + REKEY_RETRY;
                (*peer, link.address)
            })
            .collect();
        for (peer, address) in due {
            self.dial(peer, address);
        }
    }

    pub(super) async fn on_message(&mut self, peer: PublicKey, message: &[u8]) {
        let Ok(packet) = serde_json::from_slice::<Packet>(message) else {
            log::debug!("{peer} sent something that is not a packet");
            return;
        };
        if packet.kind == PING {
            let device = peer.to_string();
            self.emit(|emitter| async move { LinkService::pinged(&emitter, &device).await })
                .await;
        }
    }

    pub(super) fn ping(&self, key: PublicKey) -> bool {
        let packet = Packet::new(PING, serde_json::json!({}));
        self.links
            .get(&key)
            .is_some_and(|link| link.send_if_open(packet.to_bytes()))
    }
}
