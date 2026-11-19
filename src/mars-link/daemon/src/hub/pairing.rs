use std::net::SocketAddr;

use mars_link_proto::OneTimeSecret;
use mars_link_proto::PairingCode;
use mars_link_proto::PublicKey;
use tokio::io::AsyncWriteExt;

use super::Hub;
use super::PairingUnavailable;
use crate::bus::LinkService;
use crate::pairing_window::JoinAttempt;
use crate::pairing_window::PairingWindow;
use crate::ports::listen_in_link_ports;
use crate::records_io::write_record;
use crate::store::Pair;

const FALLBACK_LAPTOP_NAME: &str = "Laptop";

impl Hub {
    pub(super) async fn start_pairing(&mut self) -> Result<String, PairingUnavailable> {
        self.refresh_networks();
        if self.networks.is_empty() {
            return Err(PairingUnavailable::NoNetwork);
        }
        let listener = listen_in_link_ports()
            .await
            .map_err(PairingUnavailable::NoPort)?;
        let port = listener
            .local_addr()
            .map_err(PairingUnavailable::NoPort)?
            .port();
        let secret = OneTimeSecret::generate();
        let code = PairingCode {
            laptop: self.identity.public(),
            secret: secret.clone(),
            addresses: self
                .networks
                .iter()
                .map(|network| SocketAddr::new(network.address.into(), port))
                .collect(),
        };
        self.pairing = Some(PairingWindow::open(
            listener,
            &self.identity,
            secret,
            self.events.clone(),
        ));
        Ok(code.to_string())
    }

    pub(super) async fn on_join_requested(&mut self, attempt: JoinAttempt) {
        let Some(window) = &mut self.pairing else {
            return;
        };
        let name = attempt.request.device_name().to_owned();
        let device = attempt.request.device().to_string();
        window.waiting = Some(attempt);
        self.emit(
            |emitter| async move { LinkService::pairing_request(&emitter, &name, &device).await },
        )
        .await;
    }

    pub(super) async fn answer_pairing(&mut self, accept: bool) -> bool {
        let Some(mut window) = self.pairing.take() else {
            return false;
        };
        let Some(attempt) = window.waiting.take() else {
            self.pairing = Some(window);
            return false;
        };
        if accept {
            self.pair_with(attempt).await;
        }
        self.emit(|emitter| async move { LinkService::pairing_ended(&emitter).await })
            .await;
        true
    }

    async fn pair_with(&mut self, attempt: JoinAttempt) {
        let (reply, paired) = attempt.request.accept(&laptop_name());
        let mut stream = attempt.stream;
        tokio::spawn(async move {
            if write_record(&mut stream, &reply).await.is_ok() {
                stream.shutdown().await.ok();
            }
        });
        log::info!("paired with {} ({})", paired.peer_name, paired.peer);
        self.pairs.retain(|pair| pair.key != paired.peer);
        self.pairs.push(Pair {
            key: paired.peer,
            name: paired.peer_name,
            secret: paired.secret,
            last_accepted: None,
            last_address: Some(attempt.from.ip()),
        });
        self.save_pairs();
        self.refresh_beacon_ports();
        self.announcing.restart();
        self.emit(|emitter| async move { LinkService::devices_changed(&emitter).await })
            .await;
    }

    pub(super) async fn end_pairing(&mut self) {
        if self.pairing.take().is_some() {
            self.emit(|emitter| async move { LinkService::pairing_ended(&emitter).await })
                .await;
        }
    }

    pub(super) async fn forget(&mut self, key: PublicKey) -> bool {
        let before = self.pairs.len();
        self.pairs.retain(|pair| pair.key != key);
        if self.pairs.len() == before {
            return false;
        }
        self.links.remove(&key);
        self.save_pairs();
        self.refresh_beacon_ports();
        self.emit(|emitter| async move { LinkService::devices_changed(&emitter).await })
            .await;
        true
    }
}

fn laptop_name() -> String {
    nix::unistd::gethostname()
        .ok()
        .and_then(|name| name.into_string().ok())
        .unwrap_or_else(|| FALLBACK_LAPTOP_NAME.to_owned())
}
