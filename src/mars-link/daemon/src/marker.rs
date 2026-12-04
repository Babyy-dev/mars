use mars_link_bluetooth::ADVERTISING;
use mars_link_bluetooth::BLUEZ;
use mars_link_bluetooth::adapter_with;
use mars_link_bluetooth::tolerate_repeats;
use zbus::Connection;
use zbus::interface;
use zbus::zvariant::ObjectPath;
use zbus::zvariant::Value;

const ADVERTISEMENT_PATH: &str = "/org/mars/Link/presence";
const SHORTEST_INTERVAL_MS: u32 = 200;
const LONGEST_INTERVAL_MS: u32 = 400;

pub(crate) struct Marker {
    system: Connection,
}

struct Advertisement {
    presence: String,
}

#[expect(
    clippy::unused_self,
    clippy::unnecessary_literal_bound,
    reason = "BlueZ reads these as properties of the object, so they are methods on it"
)]
#[interface(name = "org.bluez.LEAdvertisement1")]
impl Advertisement {
    fn release(&self) {}

    #[zbus(property, name = "Type")]
    fn kind(&self) -> &str {
        "peripheral"
    }

    #[zbus(property, name = "ServiceUUIDs")]
    fn service_uuids(&self) -> Vec<String> {
        vec![self.presence.clone()]
    }

    #[zbus(property)]
    fn min_interval(&self) -> u32 {
        SHORTEST_INTERVAL_MS
    }

    #[zbus(property)]
    fn max_interval(&self) -> u32 {
        LONGEST_INTERVAL_MS
    }
}

impl Marker {
    pub(crate) async fn new(system: Connection, presence: String) -> zbus::Result<Self> {
        system
            .object_server()
            .at(ADVERTISEMENT_PATH, Advertisement { presence })
            .await?;
        Ok(Self { system })
    }

    pub(crate) async fn set(&self, wanted: bool) -> zbus::Result<()> {
        let Some(adapter) = adapter_with(&self.system, ADVERTISING).await? else {
            return Ok(());
        };
        let path = ObjectPath::from_static_str_unchecked(ADVERTISEMENT_PATH);
        let options: std::collections::HashMap<&str, Value<'_>> = std::collections::HashMap::new();
        let call = if wanted {
            self.system
                .call_method(
                    Some(BLUEZ),
                    adapter.as_str(),
                    Some(ADVERTISING),
                    "RegisterAdvertisement",
                    &(&path, options),
                )
                .await
        } else {
            self.system
                .call_method(
                    Some(BLUEZ),
                    adapter.as_str(),
                    Some(ADVERTISING),
                    "UnregisterAdvertisement",
                    &(&path,),
                )
                .await
        };
        tolerate_repeats(call)
    }
}
