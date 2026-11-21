use std::time::Duration;

use futures_util::StreamExt;
use serde::Serialize;
use tokio::sync::{mpsc, watch};
use tokio::time;
use zbus::match_rule::Builder as MatchRuleBuilder;
use zbus::message::Type as MessageType;
use zbus::names::BusName;
use zbus::proxy::MethodFlags;
use zbus::zvariant::{DynamicDeserialize, DynamicType};
use zbus::{Connection, MatchRule, Message, MessageStream};

use super::device_places::DeviceKey;
use super::device_screen::{DeviceScreen, EdgesRow, FoldRow};
use super::geometry::Size;
use crate::module::Ctx;
use crate::util::bus_call::{self, CallError, Target};
use crate::util::objmgr;

const NAME: &str = "org.mars.Link";
const PATH: &str = "/org/mars/Link";
const INTERFACE: &str = "org.mars.Link1";
const BUS: &str = "org.freedesktop.DBus";
const CHANGED: &str = "PointersChanged";
const DISPLAYS_CHANGED: &str = "DisplaysChanged";
const ANSWER_LIMIT: Duration = Duration::from_secs(5);
const QUEUED_SIGNALS: usize = 64;

type Row = (
    String,
    String,
    String,
    u32,
    u32,
    u32,
    f64,
    f64,
    Vec<u32>,
    Vec<EdgesRow>,
    Vec<FoldRow>,
    String,
    String,
);
type DisplayRow = (String, bool, String, String);
pub(super) type PlaceRow = (String, i32, i32, i32, i32);
pub(super) type PlaceRows = watch::Sender<Option<Vec<PlaceRow>>>;

#[derive(Clone, Debug, PartialEq, Eq)]
pub(super) struct Display {
    pub key: DeviceKey,
    pub able: bool,
    pub state: String,
    pub detail: String,
}

impl Display {
    fn from_row((key, able, state, detail): DisplayRow) -> Display {
        Display {
            key: DeviceKey(key),
            able,
            state,
            detail,
        }
    }
}

pub(super) enum Seen {
    Pointers(Vec<Pointer>),
    Displays(Vec<Display>),
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Route {
    Cable,
    Bluetooth,
    NoInput,
}

impl Route {
    #[must_use]
    pub(super) fn as_str(self) -> &'static str {
        match self {
            Route::Cable => "cable",
            Route::Bluetooth => "bluetooth",
            Route::NoInput => "",
        }
    }

    fn named(word: &str) -> Route {
        [Route::Cable, Route::Bluetooth]
            .into_iter()
            .find(|route| route.as_str() == word)
            .unwrap_or(Route::NoInput)
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Link {
    Cable,
    WifiDirect,
    Wifi,
}

impl Link {
    fn named(word: &str) -> Link {
        match word {
            "cable" => Link::Cable,
            "wifi_direct" => Link::WifiDirect,
            _ => Link::Wifi,
        }
    }

    #[must_use]
    pub(super) fn as_str(self) -> &'static str {
        match self {
            Link::Cable => "cable",
            Link::WifiDirect => "wifi_direct",
            Link::Wifi => "wifi",
        }
    }

    #[must_use]
    pub(super) fn label(self) -> &'static str {
        match self {
            Link::Cable => "Cable",
            Link::WifiDirect => "Wi-Fi Direct",
            Link::Wifi => "Wi-Fi",
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Bluetooth {
    Off,
    Unpaired,
    Paired,
    Reachable,
}

impl Bluetooth {
    fn named(word: &str) -> Bluetooth {
        [Bluetooth::Unpaired, Bluetooth::Paired, Bluetooth::Reachable]
            .into_iter()
            .find(|state| state.as_str() == word)
            .unwrap_or(Bluetooth::Off)
    }

    #[must_use]
    pub(super) fn as_str(self) -> &'static str {
        match self {
            Bluetooth::Off => "off",
            Bluetooth::Unpaired => "unpaired",
            Bluetooth::Paired => "paired",
            Bluetooth::Reachable => "reachable",
        }
    }

    #[must_use]
    pub(super) fn can_pair(self) -> bool {
        matches!(self, Bluetooth::Unpaired | Bluetooth::Paired)
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub(super) struct Physical {
    pub width_mm: f64,
    pub height_mm: f64,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) struct Edges {
    pub left: i32,
    pub top: i32,
    pub right: i32,
    pub bottom: i32,
}

impl From<EdgesRow> for Edges {
    fn from((left, top, right, bottom): EdgesRow) -> Edges {
        Edges {
            left,
            top,
            right,
            bottom,
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub(super) struct Fold {
    pub line: String,
    pub edges: Edges,
    pub state: String,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub(super) struct Shape {
    pub physical: Option<Physical>,
    pub corners: Vec<u32>,
    pub cutouts: Vec<Edges>,
    pub folds: Vec<Fold>,
}

#[derive(Clone, Debug, PartialEq)]
pub(super) struct Pointer {
    pub key: DeviceKey,
    pub name: String,
    pub route: Route,
    pub bluetooth: Bluetooth,
    pub link: Link,
    pub size: Size,
    pub rotation: u32,
    pub shape: Shape,
}

impl Pointer {
    fn from_row(row: Row) -> Option<Pointer> {
        let (
            key,
            name,
            route,
            width,
            height,
            rotation,
            width_mm,
            height_mm,
            corners,
            cutouts,
            folds,
            bluetooth,
            link,
        ) = row;
        let screen = DeviceScreen::from_row((
            width, height, rotation, width_mm, height_mm, corners, cutouts, folds,
        ))?;
        Some(Pointer {
            key: DeviceKey(key),
            name,
            route: Route::named(&route),
            bluetooth: Bluetooth::named(&bluetooth),
            link: Link::named(&link),
            size: screen.size,
            rotation: screen.rotation,
            shape: screen.shape,
        })
    }
}

enum Heard {
    Owner(Option<String>),
    PointersChanged { sender: String },
    DisplaysChanged { sender: String },
}

struct Signals {
    owners: MessageStream,
    changed: MessageStream,
    displays: MessageStream,
}

impl Signals {
    async fn listen(connection: &Connection) -> zbus::Result<Signals> {
        let owners = MatchRule::builder()
            .msg_type(MessageType::Signal)
            .sender(BUS)?
            .interface(BUS)?
            .member("NameOwnerChanged")?
            .arg(0, NAME)
            .map(MatchRuleBuilder::build)?;
        let changed = MatchRule::builder()
            .msg_type(MessageType::Signal)
            .interface(INTERFACE)?
            .member(CHANGED)?
            .path(PATH)
            .map(MatchRuleBuilder::build)?;
        let displays = MatchRule::builder()
            .msg_type(MessageType::Signal)
            .interface(INTERFACE)?
            .member(DISPLAYS_CHANGED)?
            .path(PATH)
            .map(MatchRuleBuilder::build)?;
        Ok(Signals {
            owners: MessageStream::for_match_rule(owners, connection, Some(QUEUED_SIGNALS)).await?,
            changed: MessageStream::for_match_rule(changed, connection, Some(QUEUED_SIGNALS))
                .await?,
            displays: MessageStream::for_match_rule(displays, connection, Some(QUEUED_SIGNALS))
                .await?,
        })
    }

    async fn next(&mut self) -> Option<Heard> {
        loop {
            let heard = tokio::select! {
                Some(message) = self.owners.next() => message.ok().and_then(|m| owner_changed(&m)),
                Some(message) = self.changed.next() => message.ok().map(|m| pointers_changed(&m)),
                Some(message) = self.displays.next() => message.ok().map(|m| displays_changed(&m)),
                else => return None,
            };
            if let Some(heard) = heard {
                return Some(heard);
            }
        }
    }
}

fn owner_changed(message: &Message) -> Option<Heard> {
    let (_name, _old, new) = message
        .body()
        .deserialize::<(String, String, String)>()
        .ok()?;
    Some(Heard::Owner((!new.is_empty()).then_some(new)))
}

fn pointers_changed(message: &Message) -> Heard {
    let header = message.header();
    Heard::PointersChanged {
        sender: header.sender().map(ToString::to_string).unwrap_or_default(),
    }
}

fn displays_changed(message: &Message) -> Heard {
    let header = message.header();
    Heard::DisplaysChanged {
        sender: header.sender().map(ToString::to_string).unwrap_or_default(),
    }
}

async fn owner(connection: &Connection) -> Option<String> {
    let bus = zbus::fdo::DBusProxy::new(connection).await.ok()?;
    let owner = bus
        .get_name_owner(BusName::from_static_str(NAME).ok()?)
        .await;
    owner.ok().map(|owner| owner.to_string())
}

async fn call<B, R>(service: &zbus::Proxy<'_>, method: &str, body: &B) -> Result<R, CallError>
where
    B: Serialize + DynamicType,
    R: for<'d> DynamicDeserialize<'d> + Default,
{
    let flags = MethodFlags::NoAutoStart.into();
    let answer = service.call_with_flags::<_, B, R>(method, flags, body);
    let reply = time::timeout(ANSWER_LIMIT, answer)
        .await
        .map_err(|_| CallError::TimedOut(ANSWER_LIMIT))??;
    Ok(reply.unwrap_or_default())
}

async fn pointers_now(service: &zbus::Proxy<'_>) -> Vec<Pointer> {
    match call::<_, Vec<Row>>(service, "Pointers", &()).await {
        Ok(rows) => rows.into_iter().filter_map(Pointer::from_row).collect(),
        Err(error) => {
            log::debug!("arrangement: mars-link's Pointers: {error}");
            Vec::new()
        }
    }
}

async fn displays_now(service: &zbus::Proxy<'_>) -> Vec<Display> {
    match call::<_, Vec<DisplayRow>>(service, "Displays", &()).await {
        Ok(rows) => rows.into_iter().map(Display::from_row).collect(),
        Err(error) => {
            log::debug!("arrangement: mars-link's Displays: {error}");
            Vec::new()
        }
    }
}

async fn place_pointers(service: &zbus::Proxy<'_>, rows: &[PlaceRow]) {
    if let Err(error) = call::<_, ()>(service, "PlacePointers", &(rows,)).await {
        log::debug!("arrangement: mars-link's PlacePointers: {error}");
    }
}

struct Follower {
    seen: mpsc::UnboundedSender<Seen>,
    places: watch::Receiver<Option<Vec<PlaceRow>>>,
    may_place: bool,
}

impl Follower {
    async fn followed(mut self) -> zbus::Result<()> {
        let connection = Connection::session().await?;
        let mut signals = Signals::listen(&connection).await?;
        let service = objmgr::plain(&connection, NAME, PATH, INTERFACE).await?;
        let mut owner = owner(&connection).await;
        let (mut reread, mut replace, mut reread_displays) = (true, true, true);
        loop {
            if reread {
                let pointers = match owner {
                    Some(_) => pointers_now(&service).await,
                    None => Vec::new(),
                };
                if self.seen.send(Seen::Pointers(pointers)).is_err() {
                    return Ok(());
                }
            }
            if reread_displays {
                let displays = match owner {
                    Some(_) => displays_now(&service).await,
                    None => Vec::new(),
                };
                if self.seen.send(Seen::Displays(displays)).is_err() {
                    return Ok(());
                }
            }
            if replace && owner.is_some() && self.may_place {
                let rows = self.places.borrow_and_update().clone();
                if let Some(rows) = rows {
                    place_pointers(&service, &rows).await;
                }
            }
            (reread, replace, reread_displays) = (false, false, false);
            tokio::select! {
                heard = signals.next() => match heard {
                    None => return Ok(()),
                    Some(Heard::Owner(new)) => {
                        owner = new;
                        (reread, replace, reread_displays) = (true, true, true);
                    }
                    Some(Heard::PointersChanged { sender }) => {
                        reread = owner.as_ref() == Some(&sender);
                    }
                    Some(Heard::DisplaysChanged { sender }) => {
                        reread_displays = owner.as_ref() == Some(&sender);
                    }
                },
                changed = self.places.changed() => {
                    if changed.is_err() {
                        return Ok(());
                    }
                    replace = true;
                }
            }
        }
    }
}

pub(super) async fn set_display(key: &str, on: bool) -> Result<(), CallError> {
    let connection = Connection::session().await?;
    let target = Target {
        service: NAME,
        path: PATH,
        interface: INTERFACE,
    };
    bus_call::call(&connection, &target, "SetDisplay", &(key, on), ANSWER_LIMIT).await
}

pub(super) async fn pair_bluetooth(key: &str) -> Result<bool, CallError> {
    let connection = Connection::session().await?;
    let service = objmgr::plain(&connection, NAME, PATH, INTERFACE).await?;
    call::<_, bool>(&service, "PairBluetooth", &(key,)).await
}

#[must_use]
pub(super) fn follow(ctx: &Ctx) -> (mpsc::UnboundedReceiver<Seen>, PlaceRows) {
    let (seen, seen_here) = mpsc::unbounded_channel();
    let (places, places_there) = watch::channel(None);
    let follower = Follower {
        seen,
        places: places_there,
        may_place: ctx.acting().is_ok(),
    };
    ctx.spawn(async move {
        if let Err(error) = follower.followed().await {
            log::debug!("arrangement: following mars-link: {error}");
        }
    });
    (seen_here, places)
}
