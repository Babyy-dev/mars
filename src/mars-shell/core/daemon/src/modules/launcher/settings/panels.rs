use serde_json::json;

use crate::modules::launcher::act::Act;
use crate::modules::launcher::things::Thing;

use super::bluetooth;
use super::sound;
use super::wifi;

const GLYPH_SETTINGS: &str = "\u{F0493}";
pub(super) const ACTIVITY_KEY: &str = "settings:activity";
const GLYPH_ACTIVITY: &str = "\u{F012A}";
const PANEL_WEIGHT: f64 = 0.85;

#[derive(Clone, Copy, PartialEq, Eq)]
enum Title {
    Plain,
    Settings,
}

const PANELS: [(&str, &str, Title, &str); 11] = [
    ("wifi", "Wi-Fi", Title::Settings, wifi::WORDS),
    ("bluetooth", "Bluetooth", Title::Settings, bluetooth::WORDS),
    ("sound", "Sound", Title::Settings, sound::WORDS),
    (
        "vpn",
        "VPN",
        Title::Plain,
        "vpn tunnel wireguard mullvad proton",
    ),
    (
        "power",
        "Battery",
        Title::Plain,
        "battery power charge charging limit",
    ),
    (
        "notifications",
        "Notifications",
        Title::Plain,
        "notifications history alerts",
    ),
    (
        "clipboard",
        "Clipboard History",
        Title::Plain,
        "clipboard copied paste history",
    ),
    (
        "emoji",
        "Emoji",
        Title::Plain,
        "emoji emoticon kaomoji smiley",
    ),
    (
        "dictation",
        "Dictation",
        Title::Plain,
        "dictation dictate voice speech talk words snippets history copilot",
    ),
    (
        "messages",
        "Inbox",
        Title::Plain,
        "inbox messages chats whatsapp telegram mail chat message",
    ),
    (
        "session",
        "Power Menu",
        Title::Plain,
        "power menu shut down restart log out",
    ),
];

pub(super) fn things() -> Vec<Thing> {
    let mut found = panel_things();
    found.push(activity());
    found
}

fn activity() -> Thing {
    Thing::new(
        "Activity".into(),
        "Panel",
        "activity task manager monitor what is using whats using cpu memory ram processes running",
    )
    .glyph(GLYPH_ACTIVITY)
    .weight(PANEL_WEIGHT)
    .key(ACTIVITY_KEY.into())
    .act(Act::command("settings.open", json!({"page": "activity"})))
}

fn panel_things() -> Vec<Thing> {
    PANELS
        .iter()
        .map(|(panel, name, title, words)| {
            let title = match title {
                Title::Plain => (*name).to_string(),
                Title::Settings => format!("{name} Settings"),
            };
            Thing::new(title, "Panel", words)
                .glyph(GLYPH_SETTINGS)
                .weight(PANEL_WEIGHT)
                .key(format!("panel:{panel}"))
                .act(Act::open_panel(panel, &[]))
        })
        .collect()
}
