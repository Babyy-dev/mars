mod art;
mod player;

use std::collections::BTreeSet;
use std::collections::HashMap;
use std::sync::Arc;
use std::sync::Mutex;
use std::sync::MutexGuard;
use std::time::Duration;

use futures_lite::StreamExt;
use mars_link_core::DeviceView;
use mars_link_core::NodeHandle;
use mars_link_core::lock;
use mars_link_proto::PublicKey;
use serde::Deserialize;
use serde_json::Value;
use serde_json::json;
use tokio::time;
use zbus::Connection;
use zbus::MatchRule;
use zbus::MessageStream;
use zbus::fdo::DBusProxy;
use zbus::message::Type;

use self::player::NAME_PREFIX;
use self::player::OBJECT_PATH;
use self::player::PlayerError;
use crate::devices::Devices;
use crate::packet::MPRIS;
use crate::packet::Packet;

const FLUSH_DELAY: Duration = Duration::from_millis(100);
const PROXY_PLAYERS: &[&str] = &["org.mpris.MediaPlayer2.playerctld"];

struct Player {
    bus_name: String,
    owner: String,
    identity: String,
}

#[derive(Default)]
struct Shared {
    players: Mutex<Vec<Player>>,
    watching: Mutex<HashMap<PublicKey, BTreeSet<String>>>,
}

#[derive(Deserialize, Default)]
#[serde(default)]
struct Request {
    player: Option<String>,
    #[serde(rename = "requestPlayerList")]
    player_list: bool,
    #[serde(rename = "requestNowPlaying")]
    now_playing: bool,
    #[serde(rename = "requestVolume")]
    volume: bool,
    action: Option<String>,
    #[serde(rename = "Seek")]
    seek: Option<i64>,
    #[serde(rename = "SetPosition")]
    set_position: Option<i64>,
    #[serde(rename = "setVolume")]
    set_volume: Option<i64>,
    #[serde(rename = "setLoopStatus")]
    set_loop_status: Option<String>,
    #[serde(rename = "setShuffle")]
    set_shuffle: Option<bool>,
    #[serde(rename = "albumArtUrl")]
    album_art_url: Option<String>,
}

#[derive(Clone)]
pub(crate) struct Media {
    bus: Connection,
    node: NodeHandle,
    shared: Arc<Shared>,
}

impl Media {
    pub(crate) fn spawn(bus: Connection, node: NodeHandle, devices: &Devices) -> Self {
        let media = Self {
            bus,
            node,
            shared: Arc::default(),
        };
        let forgetting = Arc::clone(&media.shared);
        devices.on_forget(move |device| {
            if let Ok(peer) = device.parse::<PublicKey>() {
                lock(&forgetting.watching).remove(&peer);
            }
        });
        let following = media.clone();
        tokio::spawn(async move {
            if let Err(error) = following.follow().await {
                log::warn!("media control stopped following players: {error}");
            }
        });
        media
    }

    pub(crate) fn request(&self, peer: PublicKey, body: Value) {
        let Ok(request) = serde_json::from_value::<Request>(body) else {
            log::debug!("{peer} sent a media request that does not parse");
            return;
        };
        tokio::spawn(self.clone().answer(peer, request));
    }

    async fn answer(self, peer: PublicKey, request: Request) {
        let target = request
            .player
            .as_deref()
            .and_then(|label| self.bus_name(label));
        self.watch(peer, request.player.as_deref());
        if let Some(name) = &target {
            self.perform(name, &request).await;
        }
        if request.player_list {
            self.send(peer, &self.player_list()).await;
        }
        if let (Some(name), Some(label), Some(url)) =
            (&target, &request.player, &request.album_art_url)
        {
            self.send_art(peer, name, label, url).await;
        }
        if let (Some(name), Some(label)) = (&target, &request.player)
            && (request.now_playing || request.volume)
        {
            match player::status(&self.bus, name, label).await {
                Ok(body) => self.send(peer, &Packet::new(MPRIS, body)).await,
                Err(error) => log::debug!("a player's state was not read: {error}"),
            }
        }
    }

    async fn send_art(&self, peer: PublicKey, name: &str, label: &str, url: &str) {
        match player::art_url(&self.bus, name).await {
            Ok(current) if !url.is_empty() && current == url => {}
            Ok(_) => return,
            Err(error) => {
                log::debug!("a player's art was not read: {error}");
                return;
            }
        }
        let Some(art) = art::encoded(url) else {
            log::debug!("a player's art is not a readable image");
            return;
        };
        let body = json!({
            "player": label,
            "transferringAlbumArt": true,
            "albumArtUrl": url,
            "albumArt": art,
        });
        self.send(peer, &Packet::new(MPRIS, body)).await;
    }

    async fn perform(&self, name: &str, request: &Request) {
        let bus = &self.bus;
        let mut results = Vec::new();
        if let Some(action) = &request.action {
            results.push(player::act(bus, name, action).await);
        }
        if let Some(micros) = request.seek {
            results.push(player::seek(bus, name, micros).await);
        }
        if let Some(millis) = request.set_position {
            results.push(player::set_position(bus, name, millis).await);
        }
        if let Some(percent) = request.set_volume {
            results.push(player::set_volume(bus, name, percent).await);
        }
        if let Some(mode) = &request.set_loop_status {
            results.push(player::set_loop_status(bus, name, mode).await);
        }
        if let Some(on) = request.set_shuffle {
            results.push(player::set_shuffle(bus, name, on).await);
        }
        for error in results.into_iter().filter_map(Result::err) {
            log::debug!("a media request failed: {error}");
        }
    }

    async fn follow(&self) -> Result<(), PlayerError> {
        let dbus = DBusProxy::new(&self.bus).await?;
        let mut owners = dbus.receive_name_owner_changed().await?;
        let rule = MatchRule::builder()
            .msg_type(Type::Signal)
            .path(OBJECT_PATH)?
            .build();
        let mut signals = MessageStream::for_match_rule(rule, &self.bus, None).await?;
        for name in dbus.list_names().await? {
            let name = name.to_string();
            if is_player(&name)
                && let Ok(owner) = dbus.get_name_owner(name.as_str().try_into()?).await
            {
                self.add(name, owner.to_string()).await;
            }
        }
        let mut dirty = BTreeSet::new();
        let flush = time::sleep(FLUSH_DELAY);
        tokio::pin!(flush);
        loop {
            tokio::select! {
                Some(change) = owners.next() => {
                    let args = change.args()?;
                    let name = args.name().to_string();
                    if !is_player(&name) {
                        continue;
                    }
                    self.remove(&name);
                    if let Some(owner) = args.new_owner().as_ref() {
                        self.add(name, owner.to_string()).await;
                    }
                    self.announce_list().await;
                }
                Some(Ok(message)) = signals.next() => {
                    let Some(sender) = message.header().sender().map(ToString::to_string) else {
                        continue;
                    };
                    if let Some(name) = self.name_of_owner(&sender) {
                        if dirty.is_empty() {
                            flush.as_mut().reset(time::Instant::now() + FLUSH_DELAY);
                        }
                        dirty.insert(name);
                    }
                }
                () = &mut flush, if !dirty.is_empty() => {
                    for name in std::mem::take(&mut dirty) {
                        tokio::spawn(self.clone().push_status(name));
                    }
                }
                else => return Ok(()),
            }
        }
    }

    async fn add(&self, bus_name: String, owner: String) {
        let identity = player::identity(&self.bus, &bus_name)
            .await
            .unwrap_or_else(|_| bus_name.trim_start_matches(NAME_PREFIX).to_owned());
        self.players().push(Player {
            bus_name,
            owner,
            identity,
        });
    }

    fn remove(&self, bus_name: &str) {
        self.players().retain(|player| player.bus_name != bus_name);
    }

    fn players(&self) -> MutexGuard<'_, Vec<Player>> {
        lock(&self.shared.players)
    }

    fn watchers(&self) -> MutexGuard<'_, HashMap<PublicKey, BTreeSet<String>>> {
        lock(&self.shared.watching)
    }

    fn watch(&self, peer: PublicKey, label: Option<&str>) {
        let mut watching = self.watchers();
        let labels = watching.entry(peer).or_default();
        if let Some(label) = label {
            labels.insert(label.to_owned());
        }
    }

    fn labelled(&self) -> Vec<(String, String)> {
        let mut players = self.players();
        players.sort_by(|left, right| left.bus_name.cmp(&right.bus_name));
        let mut seen: HashMap<&str, usize> = HashMap::new();
        players
            .iter()
            .map(|player| {
                let count = seen.entry(&player.identity).or_default();
                *count += 1;
                let label = if *count == 1 {
                    player.identity.clone()
                } else {
                    format!("{} ({count})", player.identity)
                };
                (label, player.bus_name.clone())
            })
            .collect()
    }

    fn bus_name(&self, label: &str) -> Option<String> {
        self.labelled()
            .into_iter()
            .find_map(|(candidate, name)| (candidate == label).then_some(name))
    }

    fn label_of(&self, bus_name: &str) -> Option<String> {
        self.labelled()
            .into_iter()
            .find_map(|(label, name)| (name == bus_name).then_some(label))
    }

    fn name_of_owner(&self, owner: &str) -> Option<String> {
        self.players()
            .iter()
            .find(|player| player.owner == owner)
            .map(|player| player.bus_name.clone())
    }

    fn player_list(&self) -> Packet {
        let labels: Vec<String> = self
            .labelled()
            .into_iter()
            .map(|(label, _)| label)
            .collect();
        Packet::new(
            MPRIS,
            json!({ "playerList": labels, "supportAlbumArtPayload": true }),
        )
    }

    async fn announce_list(&self) {
        let packet = self.player_list();
        for peer in self.linked_watchers(None).await {
            self.send(peer, &packet).await;
        }
    }

    async fn push_status(self, bus_name: String) {
        let Some(label) = self.label_of(&bus_name) else {
            return;
        };
        let peers = self.linked_watchers(Some(&label)).await;
        if peers.is_empty() {
            return;
        }
        match player::status(&self.bus, &bus_name, &label).await {
            Ok(body) => {
                let packet = Packet::new(MPRIS, body);
                for peer in peers {
                    self.send(peer, &packet).await;
                }
            }
            Err(error) => log::debug!("a player's state was not read: {error}"),
        }
    }

    async fn linked_watchers(&self, label: Option<&str>) -> Vec<PublicKey> {
        let Ok(devices) = self.node.devices().await else {
            return Vec::new();
        };
        let watching = self.watchers();
        devices
            .into_iter()
            .filter(DeviceView::is_linked)
            .filter_map(|device| device.key.parse::<PublicKey>().ok())
            .filter(|peer| {
                watching
                    .get(peer)
                    .is_some_and(|labels| label.is_none_or(|label| labels.contains(label)))
            })
            .collect()
    }

    async fn send(&self, peer: PublicKey, packet: &Packet) {
        if self.node.send(peer, packet.to_bytes()).await.is_err() {
            log::debug!("{} was not sent: mars-link is stopping", packet.kind);
        }
    }
}

fn is_player(bus_name: &str) -> bool {
    bus_name.starts_with(NAME_PREFIX) && !PROXY_PLAYERS.contains(&bus_name)
}
