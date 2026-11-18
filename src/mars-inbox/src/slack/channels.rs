//! A channel's people, to mention: `conversations.members` (up to 1000), named from the
//! people kept, and @here and @channel; a DM's one person. Kept 10 minutes per chat, since
//! the composer asks each time "@" is typed.

use std::sync::Arc;
use std::time::{Duration, Instant};

use anyhow::Result;
use serde_json::Value;

use super::{Sl, people};

const PAGES: usize = 5;
const KEPT_FOR: Duration = Duration::from_secs(600);

/// Whom a message in `chat` can mention, as (id, name): you left out; "!here" and "!channel"
/// first in a channel.
pub async fn members(sl: &Arc<Sl>, chat: &str) -> Result<Vec<(String, String)>> {
    if let Some((at, kept)) = sl.members.lock().unwrap().get(chat)
        && at.elapsed() < KEPT_FOR
    {
        return Ok(kept.clone());
    }
    let kind = sl.store.kind(chat);
    let me = sl.me_id();
    let ids: Vec<String> = if kind == "dm" {
        sl.dm_people.lock().unwrap().get(chat).cloned().into_iter().collect()
    } else {
        let api = sl.api()?;
        let mut ids = Vec::new();
        let mut cursor = String::new();
        for _ in 0..PAGES {
            let mut form = vec![("channel", chat), ("limit", "200")];
            if !cursor.is_empty() {
                form.push(("cursor", &cursor));
            }
            let page = api.call("conversations.members", &form).await?;
            ids.extend(page.get("members").and_then(Value::as_array).into_iter().flatten().filter_map(Value::as_str).map(str::to_string));
            cursor = page.pointer("/response_metadata/next_cursor").and_then(Value::as_str).unwrap_or_default().to_string();
            if cursor.is_empty() {
                break;
            }
        }
        ids
    };
    people::want(sl, ids.clone()).await;
    let mut named: Vec<(String, String)> = ids
        .into_iter()
        .filter(|id| *id != me)
        .filter(|id| sl.people.get(id).is_none_or(|p| !p.deleted))
        .map(|id| {
            let name = sl.person_name(&id);
            (id, name)
        })
        .collect();
    named.sort_by_key(|(_, name)| name.to_lowercase());
    if matches!(kind.as_str(), "channel" | "private") {
        named.insert(0, ("!channel".into(), "channel".into()));
        named.insert(0, ("!here".into(), "here".into()));
    }
    sl.members.lock().unwrap().insert(chat.to_string(), (Instant::now(), named.clone()));
    Ok(named)
}
