use serde_json::{Value, json};

use super::anchoring::Placed;
use super::device_places::DevicePlace;
use super::identity::{self, Connected, ScreenId};
use super::layout::Layout;
use super::layout_file::Choices;
use super::output::Output;
use super::pointers::{Bluetooth, Display, Face, Pointer, Route};
use super::screen::{Screen, Use};
use super::smooth_at_login::SmoothAtLogin;
use crate::modules::link::devices::Link;

pub(super) const TOPIC: &str = "arrangement";
const NO_ROUTE_NO_BLUETOOTH: &str = "Plug in the cable to share the pointer";
const NOT_PAIRED: &str = "Not paired over Bluetooth yet";

pub(super) struct Shown<'a> {
    pub layout: &'a Layout,
    pub connected: &'a Connected,
    pub choices: Choices,
    pub mirroring: bool,
    pub seconds_left: Option<u64>,
    pub smooth: &'a SmoothAtLogin,
    pub devices: Vec<Value>,
    pub paired: Vec<Value>,
}

#[must_use]
pub(super) fn state(shown: &Shown<'_>) -> Value {
    let things: Vec<Value> = shown
        .connected
        .screens
        .iter()
        .filter_map(|(id, output)| {
            let screen = shown.layout.screens.get(id)?;
            Some(thing(shown, id, output, screen))
        })
        .collect();
    json!({
        "things": things,
        "devices": shown.devices,
        "paired": shown.paired,
        "mirroring": shown.mirroring,
        "trying": shown.seconds_left.map(|left| json!({"left": left})),
        "choices": shown.choices.to_json(),
    })
}

fn thing(shown: &Shown<'_>, id: &ScreenId, output: &Output, screen: &Screen) -> Value {
    let sizes = screen.sizes(output);
    let logical = screen.logical_size();
    let at = match (screen.use_as, shown.layout.main()) {
        (Use::Mirror, Some((_, main))) => main.at,
        _ => screen.at,
    };
    let sizes_json: Vec<Value> = sizes
        .scales
        .iter()
        .map(|scale| {
            let mut sized = screen.clone();
            sized.scale = *scale;
            let size = sized.logical_size();
            json!({"scale": scale, "width": size.width, "height": size.height})
        })
        .collect();
    let resolutions: Vec<Value> = output
        .resolutions()
        .iter()
        .map(|resolution| {
            json!({"key": resolution.to_string(), "width": resolution.width,
                   "height": resolution.height})
        })
        .collect();
    let mut thing = json!({
        "id": id.0,
        "connector": output.name,
        "name": identity::name_of(output),
        "label": identity::label_of(output),
        "detail": identity::detail_of(output),
        "internal": output.internal(),
        "use": screen.use_as.as_str(),
        "x": at.x,
        "y": at.y,
        "width": logical.width,
        "height": logical.height,
        "sizes": sizes_json,
        "size": sizes.current,
        "best": sizes.best,
        "resolutions": resolutions,
        "resolution": screen.mode.resolution.to_string(),
        "rates": output.rates_at(screen.mode.resolution),
        "rate": screen.mode.rate,
        "rotation": screen.rotation.degrees(),
        "smooth": {
            "capable": output.vrr_capable(),
            "on": screen.smooth,
            "at_next_login": shown.smooth.waits_for_login(id),
        },
        "colour": screen.colour.as_str(),
        "depth": screen.depth.bits(),
        "hdr": {"capable": output.hdr_capable(), "on": screen.hdr},
        "workspaces": screen.workspaces.as_str(),
        "backlight": output.internal(),
    });
    if let Some(name) = screen.profile.as_ref().and_then(|path| path.file_name()) {
        thing["profile"] = json!(name.to_string_lossy());
    }
    thing
}

#[must_use]
pub(super) fn device(
    pointer: &Pointer,
    placed: &Placed,
    place: &DevicePlace,
    display: Option<&Display>,
    asked: bool,
) -> Value {
    let display = match display {
        Some(display) => json!({
            "able": display.able,
            "state": display.state,
            "detail": display.detail,
        }),
        None => json!({"able": false, "state": "off", "detail": ""}),
    };
    json!({
        "id": pointer.key.0,
        "name": pointer.name,
        "label": pointer.name,
        "route": pointer.route.as_str(),
        "link": pointer.link.as_str(),
        "x": placed.rect.at.x,
        "y": placed.rect.at.y,
        "width": placed.rect.size.width,
        "height": placed.rect.size.height,
        "beside": placed.beside.0,
        "pointer": place.pointer,
        "pointer_able": pointer.route != Route::NoInput,
        "pointer_note": pointer_note(pointer, asked),
        "bluetooth": pointer.bluetooth.as_str(),
        "can_pair": pointer.route == Route::NoInput && pointer.bluetooth.can_pair(),
        "bluetooth_paired": pointer.bluetooth.is_paired(),
        "pair_asked": asked,
        "display": display,
        "screen": pointer.screen.json(),
    })
}

#[must_use]
pub(super) fn face(face: Option<&Face>) -> Value {
    face.map_or(
        Value::Null,
        |face| json!({"colours": face.colours, "picture": face.picture}),
    )
}

fn pointer_note(pointer: &Pointer, asked: bool) -> String {
    if pointer.route != Route::NoInput {
        return String::new();
    }
    if pointer.link == Link::Cable && pointer.bluetooth != Bluetooth::Unpaired {
        return format!("Can't reach {} right now", pointer.name);
    }
    match (pointer.bluetooth, asked) {
        (Bluetooth::Off, _) => NO_ROUTE_NO_BLUETOOTH.into(),
        (Bluetooth::Unpaired, false) => NOT_PAIRED.into(),
        (Bluetooth::Unpaired, true) => format!("Accept the request on {}", pointer.name),
        (Bluetooth::Paired, false) => format!(
            "Not connected: turn on Bluetooth on {} or plug in the cable",
            pointer.name
        ),
        (Bluetooth::Paired, true) => format!("Waiting for {} to connect", pointer.name),
        (Bluetooth::Reachable, _) => String::new(),
    }
}
