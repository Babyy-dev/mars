use std::net::IpAddr;
use std::net::SocketAddr;

use mars_link_proto::OneTimeSecret;
use mars_link_proto::Paired;
use mars_link_proto::PairingCode;
use mars_link_proto::PublicKey;
use tokio::io::AsyncWriteExt;

use super::Hub;
use super::Notice;
use super::PairingUnavailable;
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
        self.pairing = Some(PairingWindow::open(
            listener,
            &self.identity,
            offer,
            self.events.clone(),
        ));
        Ok(code)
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

    pub(super) fn on_join_requested(&mut self, attempt: JoinAttempt) {
        let Some(window) = &mut self.pairing else {
            return;
        };
        let name = attempt.request.device_name().to_owned();
        let device = attempt.request.device();
        let description = attempt.request.device_description().to_vec();
        window.waiting = Some(attempt);
        self.notify(Notice::PairingRequest {
            name,
            device,
            description,
        });
    }

    pub(super) fn on_join_withdrawn(&mut self, from: SocketAddr) {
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
        self.add_pair(paired, from.ip(), None);
    }

    pub(super) fn add_pair(
        &mut self,
        paired: Paired,
        address: IpAddr,
        direct_group: Option<Group>,
    ) {
        log::info!("paired with {} ({})", paired.peer_name, paired.peer);
        self.pairs.retain(|pair| pair.key != paired.peer);
        self.pairs.push(Pair {
            key: paired.peer,
            name: paired.peer_name,
            secret: paired.secret,
            last_accepted: None,
            last_address: Some(address),
            direct_group,
        });
        self.save_pairs();
        self.refresh_beacon_ports();
        self.announcing.restart();
        self.notify(Notice::DevicesChanged);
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
