use std::collections::HashMap;

use zbus::Connection;
use zbus::interface;
use zbus::zvariant::ObjectPath;
use zbus::zvariant::Value;

use crate::bluez::ADVERT_PATH;
use crate::bluez::ADVERTISING;
use crate::bluez::BLUEZ;
use crate::bluez::tolerate_repeats;

const PAIRING_SHORTEST_MS: u32 = 100;
const PAIRING_LONGEST_MS: u32 = 150;
const RETURN_SHORTEST_MS: u32 = 150;
const RETURN_LONGEST_MS: u32 = 300;

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub(crate) enum Calling {
    #[default]
    Off,
    Pairing,
    Returning,
}

pub(crate) struct Advert {
    pub(crate) calling: Calling,
    pub(crate) presence: String,
}

#[interface(name = "org.bluez.LEAdvertisement1")]
impl Advert {
    #[expect(
        clippy::unused_self,
        reason = "BlueZ only tells the advertisement it is let go"
    )]
    fn release(&self) {}

    #[expect(
        clippy::unused_self,
        clippy::unnecessary_literal_bound,
        reason = "BlueZ reads these as properties of the object, so they are methods on it"
    )]
    #[zbus(property, name = "Type")]
    fn kind(&self) -> &str {
        "peripheral"
    }

    #[zbus(property, name = "ServiceUUIDs")]
    fn service_uuids(&self) -> Vec<String> {
        match self.calling {
            Calling::Pairing => vec![self.presence.clone()],
            Calling::Off | Calling::Returning => Vec::new(),
        }
    }

    #[zbus(property)]
    fn min_interval(&self) -> u32 {
        match self.calling {
            Calling::Pairing => PAIRING_SHORTEST_MS,
            Calling::Off | Calling::Returning => RETURN_SHORTEST_MS,
        }
    }

    #[zbus(property)]
    fn max_interval(&self) -> u32 {
        match self.calling {
            Calling::Pairing => PAIRING_LONGEST_MS,
            Calling::Off | Calling::Returning => RETURN_LONGEST_MS,
        }
    }
}

pub(crate) async fn export(system: &Connection, presence: String) -> zbus::Result<()> {
    let advert = Advert {
        calling: Calling::Off,
        presence,
    };
    system.object_server().at(ADVERT_PATH, advert).await?;
    Ok(())
}

pub(crate) async fn call(system: &Connection, adapter: &str, calling: Calling) -> zbus::Result<()> {
    let path = ObjectPath::from_static_str_unchecked(ADVERT_PATH);
    tolerate_repeats(
        system
            .call_method(
                Some(BLUEZ),
                adapter,
                Some(ADVERTISING),
                "UnregisterAdvertisement",
                &(&path,),
            )
            .await,
    )?;
    if calling == Calling::Off {
        return Ok(());
    }
    system
        .object_server()
        .interface::<_, Advert>(ADVERT_PATH)
        .await?
        .get_mut()
        .await
        .calling = calling;
    let options: HashMap<&str, Value<'_>> = HashMap::new();
    tolerate_repeats(
        system
            .call_method(
                Some(BLUEZ),
                adapter,
                Some(ADVERTISING),
                "RegisterAdvertisement",
                &(&path, options),
            )
            .await,
    )
}
