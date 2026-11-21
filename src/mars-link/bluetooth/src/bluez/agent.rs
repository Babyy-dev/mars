#![expect(
    clippy::used_underscore_binding,
    reason = "zbus's interface macro passes on the arguments an agent method ignores"
)]

use std::sync::Arc;
use std::time::Instant;

use zbus::Connection;
use zbus::interface;
use zbus::message::Header;
use zbus::zvariant::OwnedObjectPath;

use crate::bluez::BLUEZ;
use crate::bluez::BluezError;
use crate::pairing::CLAIM_WAIT;
use crate::pairing::Look;
use crate::pairing::PASSKEY_WAIT;
use crate::pairing::Verdict;
use crate::shared::Shared;

const NOT_EXPECTED: &str = "no linked device asked to pair";
const NOT_BLUETOOTHD: &str = "not bluetoothd";
const ONLY_CONFIRMATION: &str = "mars-link pairs by comparing numbers only";

pub(crate) struct Agent {
    pub(crate) shared: Arc<Shared>,
}

async fn from_bluetoothd(system: &Connection, header: &Header<'_>) -> bool {
    let Ok(dbus) = zbus::fdo::DBusProxy::new(system).await else {
        return false;
    };
    let Ok(name) = zbus::names::BusName::try_from(BLUEZ) else {
        return false;
    };
    let owner = dbus.get_name_owner(name).await.ok();
    let sender = header.sender().map(ToString::to_string);
    owner.is_some_and(|owner| Some(owner.to_string()) == sender)
}

impl Agent {
    async fn verdict(&self, passkey: u32) -> Verdict {
        let deadline = tokio::time::Instant::now() + PASSKEY_WAIT;
        let mut look = Look::First;
        loop {
            let told = self.shared.passkeys.notified();
            tokio::pin!(told);
            told.as_mut().enable();
            let verdict = self
                .shared
                .hub()
                .pairings
                .decide(passkey, look, Instant::now());
            if verdict != Verdict::Wait {
                return verdict;
            }
            look = Look::Again;
            if tokio::time::timeout_at(deadline, told).await.is_err() {
                return self
                    .shared
                    .hub()
                    .pairings
                    .decide(passkey, Look::Last, Instant::now());
            }
        }
    }
}

#[interface(name = "org.bluez.Agent1")]
impl Agent {
    #[expect(
        clippy::unused_self,
        reason = "BlueZ only tells the agent it is let go"
    )]
    fn release(&self) {}

    #[expect(clippy::unused_self, reason = "every PIN request is refused")]
    fn request_pin_code(&self, _device: OwnedObjectPath) -> Result<String, BluezError> {
        log::info!("a Bluetooth pairing asked for a PIN and was refused");
        Err(BluezError::Rejected(ONLY_CONFIRMATION.into()))
    }

    #[expect(clippy::unused_self, reason = "every PIN display is refused")]
    fn display_pin_code(&self, _device: OwnedObjectPath, _pin: String) -> Result<(), BluezError> {
        log::info!("a Bluetooth pairing wanted a PIN shown and was refused");
        Err(BluezError::Rejected(ONLY_CONFIRMATION.into()))
    }

    #[expect(clippy::unused_self, reason = "every passkey request is refused")]
    fn request_passkey(&self, _device: OwnedObjectPath) -> Result<u32, BluezError> {
        log::info!("a Bluetooth pairing asked for a typed passkey and was refused");
        Err(BluezError::Rejected(ONLY_CONFIRMATION.into()))
    }

    #[expect(clippy::unused_self, reason = "every passkey display is refused")]
    fn display_passkey(
        &self,
        _device: OwnedObjectPath,
        _passkey: u32,
        _entered: u16,
    ) -> Result<(), BluezError> {
        log::info!("a Bluetooth pairing wanted a passkey shown and was refused");
        Err(BluezError::Rejected(ONLY_CONFIRMATION.into()))
    }

    async fn request_confirmation(
        &self,
        #[zbus(header)] header: Header<'_>,
        #[zbus(connection)] system: &Connection,
        device: OwnedObjectPath,
        passkey: u32,
    ) -> Result<(), BluezError> {
        if !from_bluetoothd(system, &header).await {
            log::warn!("a pairing confirmation not sent by bluetoothd was refused");
            return Err(BluezError::Rejected(NOT_BLUETOOTHD.into()));
        }
        match self.verdict(passkey).await {
            Verdict::Confirm {
                device: linked,
                checked,
            } => {
                log::info!(
                    "Bluetooth pairing for {linked} confirmed ({})",
                    if checked {
                        "numbers matched over the link"
                    } else {
                        "no numbers came over the link; unclaimed bonds are removed"
                    }
                );
                let mut hub = self.shared.hub();
                hub.await_claim(device.as_str(), Instant::now() + CLAIM_WAIT);
                self.shared.save(&mut hub);
                Ok(())
            }
            Verdict::Wait | Verdict::Refuse => {
                log::info!("a Bluetooth pairing nobody asked for over the link was refused");
                Err(BluezError::Rejected(NOT_EXPECTED.into()))
            }
        }
    }

    #[expect(clippy::unused_self, reason = "pairing without numbers is refused")]
    fn request_authorization(&self, _device: OwnedObjectPath) -> Result<(), BluezError> {
        log::info!("a Bluetooth pairing without numbers (Just Works) was refused");
        Err(BluezError::Rejected(ONLY_CONFIRMATION.into()))
    }

    #[expect(clippy::unused_self, reason = "no service is authorised here")]
    fn authorize_service(&self, _device: OwnedObjectPath, _uuid: String) -> Result<(), BluezError> {
        log::info!("a Bluetooth service authorisation was refused");
        Err(BluezError::Rejected(NOT_EXPECTED.into()))
    }

    #[expect(clippy::unused_self, reason = "nothing waits on the user here")]
    fn cancel(&self) {}
}
