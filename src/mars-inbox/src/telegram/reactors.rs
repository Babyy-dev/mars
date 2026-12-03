use anyhow::Result;
use grammers_session::types::PeerId;
use grammers_tl_types as tl;

use crate::bus::reactors_by_emoji;

use super::Tg;
use super::sync::{self, chat_id};
use super::incoming;

const LISTED_AT_MOST: i32 = 100;
const DELETED: &str = "Deleted Account";

/// Who answered a message with each emoji, newest first ("You" for you). A channel keeps its
/// readers' reactions to itself: there, nobody.
pub async fn reactors(tg: &Tg, chat: &str, message: &str) -> Result<Vec<(String, Vec<String>)>> {
    let client = tg.client()?;
    let peer = sync::peer_ref(tg, chat).await?;
    let asked = tl::functions::messages::GetMessageReactionsList {
        peer: peer.into(),
        id: sync::message_id(message)?,
        reaction: None,
        offset: None,
        limit: LISTED_AT_MOST,
    };
    let tl::enums::messages::MessageReactionsList::List(list) = match client.invoke(&asked).await {
        Ok(list) => list,
        Err(e) if e.is("BROADCAST_FORBIDDEN") => return Ok(Vec::new()),
        Err(e) => return Err(e.into()),
    };
    let names = sync::remember_peers(tg, client, list.users, list.chats).await;
    let pairs = list.reactions.iter().filter_map(|tl::enums::MessagePeerReaction::Reaction(reaction)| {
        let emoji = incoming::emoji_of(&reaction.reaction)?;
        let name = if reaction.my {
            "You".to_string()
        } else {
            names.get(&chat_id(PeerId::from(reaction.peer_id.clone()))).cloned().unwrap_or_else(|| DELETED.to_string())
        };
        Some((emoji, name))
    });
    Ok(reactors_by_emoji(pairs))
}
