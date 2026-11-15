use super::ONE_OF_MANY;
use super::sources::Chat;
use super::sources::Sources;
use crate::modules::launcher::act::Act;
use crate::modules::launcher::things::Thing;

const GLYPH_CHAT: &str = "\u{F0361}";

pub(super) fn things(sources: &dyn Sources) -> Vec<Thing> {
    sources
        .chats()
        .iter()
        .flat_map(|(service, chats)| chats.iter().map(move |chat| chat_thing(service, chat)))
        .collect()
}

fn chat_thing(service: &str, chat: &Chat) -> Thing {
    let unread = if chat.unread == 0 {
        String::new()
    } else {
        format!("{} unread", chat.unread)
    };
    Thing::new(
        format!("Message {}", chat.name),
        service,
        &format!("message chat text write reply {service} {}", chat.name),
    )
    .glyph(GLYPH_CHAT)
    .sub(unread)
    .weight(ONE_OF_MANY)
    .key(format!("chat:{service}:{}", chat.id))
    .act(Act::open_panel("inbox", &[service, chat.id.as_str()]))
}
