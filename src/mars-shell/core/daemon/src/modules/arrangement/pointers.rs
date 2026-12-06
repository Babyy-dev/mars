use tokio::sync::{mpsc, watch};
use zbus::Connection;

use super::device_places::DeviceKey;
use super::device_screen::{DeviceScreen, EdgesRow, FoldRow};
use crate::module::Ctx;
use crate::modules::link::devices::Link;
use crate::modules::link::service::{self, Heard, Said, Service, Signals};
use crate::util::bus_call::CallError;

pub(in crate::modules) type PointerRow = (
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
pub(in crate::modules) type DisplayRow = (String, bool, String, String);
pub(in crate::modules) type FaceRow = (String, Vec<String>, String);
pub(in crate::modules) type PlaceRow = (String, i32, i32, i32, i32);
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

#[derive(Clone, Debug, PartialEq, Eq)]
pub(super) struct Face {
    pub key: DeviceKey,
    pub colours: Vec<String>,
    pub picture: String,
}

impl Face {
    fn from_row((key, colours, picture): FaceRow) -> Face {
        Face {
            key: DeviceKey(key),
            colours,
            picture,
        }
    }
}

pub(super) enum Seen {
    Pointers(Vec<Pointer>),
    Screens(Vec<KnownScreen>),
    Displays(Vec<Display>),
    Faces(Vec<Face>),
    BluetoothAudio(Vec<DeviceKey>),
    PointerSharing(Option<Vec<DeviceKey>>),
}

#[derive(Clone, Debug, PartialEq)]
pub(super) struct KnownScreen {
    pub key: DeviceKey,
    pub screen: DeviceScreen,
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

    #[must_use]
    pub(super) fn is_paired(self) -> bool {
        matches!(self, Bluetooth::Paired | Bluetooth::Reachable)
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
    pub screen: DeviceScreen,
}

impl Pointer {
    fn from_row(row: PointerRow) -> Option<Pointer> {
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
            screen,
        })
    }
}

async fn pointers_now(service: &Service) -> Vec<Pointer> {
    match service.pointers().await {
        Ok(rows) => rows.into_iter().filter_map(Pointer::from_row).collect(),
        Err(error) => {
            log::debug!("arrangement: mars-link's Pointers: {error}");
            Vec::new()
        }
    }
}

async fn screens_now(service: &Service) -> Vec<KnownScreen> {
    match service.screens().await {
        Ok(rows) => rows
            .into_iter()
            .filter_map(|(key, row)| {
                Some(KnownScreen {
                    key: DeviceKey(key),
                    screen: DeviceScreen::from_row(row)?,
                })
            })
            .collect(),
        Err(error) => {
            log::debug!("arrangement: mars-link's Screens: {error}");
            Vec::new()
        }
    }
}

async fn displays_now(service: &Service) -> Vec<Display> {
    match service.displays().await {
        Ok(rows) => rows.into_iter().map(Display::from_row).collect(),
        Err(error) => {
            log::debug!("arrangement: mars-link's Displays: {error}");
            Vec::new()
        }
    }
}

async fn faces_now(service: &Service) -> Vec<Face> {
    match service.faces().await {
        Ok(rows) => rows.into_iter().map(Face::from_row).collect(),
        Err(error) => {
            log::debug!("arrangement: mars-link's Faces: {error}");
            Vec::new()
        }
    }
}

async fn bluetooth_audio_now(service: &Service) -> Vec<DeviceKey> {
    match service.bluetooth_audio().await {
        Ok(keys) => keys.into_iter().map(DeviceKey).collect(),
        Err(error) => {
            log::debug!("arrangement: mars-link's BluetoothAudio: {error}");
            Vec::new()
        }
    }
}

async fn pointer_sharing_now(service: &Service) -> Option<Vec<DeviceKey>> {
    match service.pointer_sharing().await {
        Ok(keys) => Some(keys.into_iter().map(DeviceKey).collect()),
        Err(error) => {
            log::debug!("arrangement: mars-link's PointerSharing: {error}");
            None
        }
    }
}

async fn place_pointers(service: &Service, rows: &[PlaceRow]) {
    if let Err(error) = service.place_pointers(rows).await {
        log::debug!("arrangement: mars-link's PlacePointers: {error}");
    }
}

#[derive(Clone, Copy)]
struct Stale {
    pointers: bool,
    displays: bool,
    faces: bool,
}

impl Stale {
    const ALL: Stale = Stale {
        pointers: true,
        displays: true,
        faces: true,
    };
    const NONE: Stale = Stale {
        pointers: false,
        displays: false,
        faces: false,
    };
}

struct Follower {
    seen: mpsc::UnboundedSender<Seen>,
    places: watch::Receiver<Option<Vec<PlaceRow>>>,
    may_place: bool,
}

impl Follower {
    async fn caught_up(
        &mut self,
        service: &Service,
        owned: bool,
        stale: Stale,
        replace: bool,
    ) -> bool {
        let mut seen = Vec::new();
        if stale.pointers {
            seen.push(Seen::Pointers(if owned {
                pointers_now(service).await
            } else {
                Vec::new()
            }));
            seen.push(Seen::Screens(if owned {
                screens_now(service).await
            } else {
                Vec::new()
            }));
            seen.push(Seen::BluetoothAudio(if owned {
                bluetooth_audio_now(service).await
            } else {
                Vec::new()
            }));
            seen.push(Seen::PointerSharing(if owned {
                pointer_sharing_now(service).await
            } else {
                None
            }));
        }
        if stale.displays {
            seen.push(Seen::Displays(if owned {
                displays_now(service).await
            } else {
                Vec::new()
            }));
        }
        if stale.faces {
            seen.push(Seen::Faces(if owned {
                faces_now(service).await
            } else {
                Vec::new()
            }));
        }
        if seen.into_iter().any(|news| self.seen.send(news).is_err()) {
            return false;
        }
        if replace && owned && self.may_place {
            let rows = self.places.borrow_and_update().clone();
            if let Some(rows) = rows {
                place_pointers(service, &rows).await;
            }
        }
        true
    }

    async fn followed(mut self) -> zbus::Result<()> {
        let connection = Connection::session().await?;
        let mut signals = Signals::listen(&connection).await?;
        let service = Service::new(&connection).await?;
        let mut owner = service::owner(&connection).await;
        let mut stale = Stale::ALL;
        let mut replace = true;
        loop {
            if !self
                .caught_up(&service, owner.is_some(), stale, replace)
                .await
            {
                return Ok(());
            }
            stale = Stale::NONE;
            replace = false;
            tokio::select! {
                heard = signals.next() => match heard {
                    None => return Ok(()),
                    Some(Heard::Owner(new)) => {
                        owner = new;
                        stale = Stale::ALL;
                        replace = true;
                    }
                    Some(Heard::Said { sender, said }) if owner.as_ref() == Some(&sender) => {
                        match said {
                            Said::PointersChanged => stale.pointers = true,
                            Said::DisplaysChanged => stale.displays = true,
                            Said::FacesChanged => stale.faces = true,
                            _ => {}
                        }
                    }
                    Some(Heard::Said { .. }) => {}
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
    Service::new(&connection).await?.set_display(key, on).await
}

pub(super) async fn set_bluetooth_audio(key: &str, on: bool) -> Result<bool, CallError> {
    let connection = Connection::session().await?;
    Service::new(&connection)
        .await?
        .set_bluetooth_audio(key, on)
        .await
}

pub(super) async fn set_pointer_sharing(key: &str, on: bool) -> Result<(), CallError> {
    let connection = Connection::session().await?;
    Service::new(&connection)
        .await?
        .set_pointer_sharing(key, on)
        .await
}

pub(super) async fn pair_bluetooth(key: &str) -> Result<bool, CallError> {
    let connection = Connection::session().await?;
    Service::new(&connection).await?.pair_bluetooth(key).await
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
