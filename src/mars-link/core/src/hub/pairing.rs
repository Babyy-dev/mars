use std::net::IpAddr;
use std::net::SocketAddr;
use std::time::SystemTime;

use mars_link_proto::JoinRequest;
use mars_link_proto::OneTimeSecret;
use mars_link_proto::Paired;
use mars_link_proto::PairingCode;
use mars_link_proto::PublicKey;
use tokio::io::AsyncWriteExt;

use super::Hub;
use super::Notice;
use super::PairingUnavailable;
use crate::beacon_sockets::Sweeping;
use crate::carrier::Route;
use crate::connections::Initiation;
use crate::pairing_window::JoinAttempt;
use crate::pairing_window::Offer;
use crate::pairing_window::PairingWindow;
use crate::ports::bind_in_link_ports;
use crate::records_io::write_record;
use crate::store::Group;
use crate::store::Pair;

impl Hub {
    pub(super) fn start_pairing(&mut self) -> Result<String, PairingUnavailable> {
        self.refresh_networks();
        if self.networks.is_empty() {
            return Err(PairingUnavailable::NoNetwork);
        }
        let listener = bind_in_link_ports().map_err(PairingUnavailable::NoPort)?;
        let port = listener
            .local_addr()
            .map_err(PairingUnavailable::NoPort)?
            .port();
        let secret = OneTimeSecret::generate();
        let code = self.pairing_code(&secret, port);
        let offer = Offer {
            secret,
            port,
            code: code.clone(),
        };
        self.windows_opened += 1;
        self.pairing = Some(PairingWindow::open(
            self.windows_opened,
            listener,
            &self.identity,
            offer,
            self.events.clone(),
        ));
        self.announcing.restart();
        Ok(code)
    }

    pub(super) fn pairing_beacon(&self, now: SystemTime) -> Option<(Sweeping, u16)> {
        let window = self
            .pairing
            .as_ref()
            .filter(|window| window.waiting.is_none())?;
        let announce = window.beacons.announce(now, window.offer.port);
        Some((announce, window.beacons.port()))
    }

    pub(super) fn heard_pairing_answer(&mut self, bytes: &[u8], from: SocketAddr) -> bool {
        let Some(window) = &mut self.pairing else {
            return false;
        };
        let Some(answer) = window.beacons.hear_answer(bytes, SystemTime::now()) else {
            return false;
        };
        window.dial_answerer(SocketAddr::new(from.ip(), answer.link_port));
        true
    }

    pub(super) fn refresh_pairing_code(&mut self) {
        let Some(window) = &self.pairing else {
            return;
        };
        if self.networks.is_empty() {
            return;
        }
        let code = self.pairing_code(&window.offer.secret, window.offer.port);
        if let Some(window) = &mut self.pairing
            && window.offer.code != code
        {
            window.offer.code.clone_from(&code);
            self.notify(Notice::PairingCodeChanged { code });
        }
    }

    fn pairing_code(&self, secret: &OneTimeSecret, port: u16) -> String {
        PairingCode {
            laptop: self.identity.public(),
            secret: secret.clone(),
            addresses: self
                .networks
                .iter()
                .map(|network| SocketAddr::new(network.address.into(), port))
                .collect(),
            group: self.direct_group.clone(),
        }
        .to_string()
    }

    pub(super) fn on_bluetooth_opened(&mut self, opened: Initiation) {
        if let Some(window) = &self.pairing
            && window.waiting.is_none()
            && let Ok(request) =
                JoinRequest::read(&self.identity, &window.offer.secret, &opened.message)
        {
            log::info!("a device asked to pair over Bluetooth");
            let attempt = JoinAttempt::new(request, opened.carrier, Route::Bluetooth, &self.events);
            self.on_join_requested(attempt);
            return;
        }
        self.on_initiation(opened);
    }

    pub(super) fn on_join_requested(&mut self, attempt: JoinAttempt) {
        let Some(window) = self
            .pairing
            .as_mut()
            .filter(|window| window.waiting.is_none())
        else {
            return;
        };
        let name = attempt.request.device_name().to_owned();
        let device = attempt.request.device();
        let description = attempt.request.device_description().to_vec();
        window.hold(attempt);
        self.notify(Notice::PairingRequest {
            name,
            device,
            description,
        });
    }

    pub(super) fn on_join_withdrawn(&mut self, from: Route) {
        let withdrawn = self
            .pairing
            .as_ref()
            .and_then(|window| window.waiting.as_ref())
            .is_some_and(|attempt| attempt.from == from);
        if withdrawn {
            log::info!("the device asking to pair went away before an answer");
            self.end_pairing();
        }
    }

    pub(super) fn answer_pairing(&mut self, accept: bool) -> bool {
        let Some(mut window) = self.pairing.take() else {
            return false;
        };
        let Some(attempt) = window.waiting.take() else {
            self.pairing = Some(window);
            return false;
        };
        if accept {
            self.pair_with(attempt);
        }
        self.notify(Notice::PairingEnded);
        true
    }

    fn pair_with(&mut self, attempt: JoinAttempt) {
        let JoinAttempt {
            request,
            mut reply_to,
            from,
            ..
        } = attempt;
        let (reply, paired) = request.accept(&self.name);
        tokio::spawn(async move {
            if write_record(&mut reply_to, &reply).await.is_ok() {
                reply_to.shutdown().await.ok();
            }
        });
        self.add_pair(paired, from.peer_ip(), None);
    }

    pub(super) fn add_pair(
        &mut self,
        paired: Paired,
        address: Option<IpAddr>,
        direct_group: Option<Group>,
    ) {
        log::info!("paired with {} ({})", paired.peer_name, paired.peer);
        self.pairs.retain(|pair| pair.key != paired.peer);
        self.pairs.push(Pair {
            key: paired.peer,
            name: paired.peer_name,
            secret: paired.secret,
            last_accepted: None,
            last_address: address,
            direct_group,
        });
        self.save_pairs();
        self.refresh_beacon_ports();
        self.announcing.restart();
        self.notify(Notice::DevicesChanged);
    }

    pub(super) fn on_pairing_expired(&mut self, window: u64) {
        if self
            .pairing
            .as_ref()
            .is_some_and(|open| open.id == window && open.waiting.is_none())
        {
            self.end_pairing();
        }
    }

    pub(super) fn end_pairing(&mut self) {
        if self.pairing.take().is_some() {
            self.notify(Notice::PairingEnded);
        }
    }

    pub(super) fn forget(&mut self, key: PublicKey) -> bool {
        let before = self.pairs.len();
        self.pairs.retain(|pair| pair.key != key);
        if self.pairs.len() == before {
            return false;
        }
        self.unlink(key);
        self.save_pairs();
        self.refresh_beacon_ports();
        self.notify(Notice::DevicesChanged);
        true
    }
}
