use super::super::look::text;
use super::msg::kind;
use super::{Item, Msg, Thread};
use crate::util::py;

pub(super) fn groups(m: &Msg) -> bool {
    matches!(kind(m), "image" | "video")
        && !py::truthy_opt(m.get("gif"))
        && !py::truthy_opt(m.get("reactions"))
        && matches!(text(m, "text"), "" | "Photo" | "Video")
        && !text(m, "id").starts_with("sending-")
}

impl Thread {
    pub(super) fn album_head(&self, previous: Option<&Msg>, m: &Msg) -> Option<String> {
        let album = text(m, "album");
        let p = previous?;
        if album.is_empty() || text(p, "album") != album {
            return None;
        }
        let before = self.bubbles.get(text(p, "id"))?;
        if !groups(&before.msg) {
            return None;
        }
        Some(
            before
                .album_head
                .clone()
                .unwrap_or_else(|| text(p, "id").to_string()),
        )
    }

    pub(super) fn join(&mut self, head: &str, member: &str) {
        let h = self
            .bubbles
            .get_mut(head)
            .expect("an album's head is a bubble");
        h.album_members
            .get_or_insert_with(|| vec![head.to_string()])
            .push(member.to_string());
        self.bubbles
            .get_mut(member)
            .expect("an album's member is a bubble")
            .album_head = Some(head.to_string());
    }

    pub(super) fn dissolve(&mut self, id: &str) -> Vec<String> {
        let b = &self.bubbles[id];
        let head = match (&b.album_head, &b.album_members) {
            (Some(h), _) => h.clone(),
            (None, Some(_)) => id.to_string(),
            _ => return Vec::new(),
        };
        let members = self
            .bubbles
            .get_mut(&head)
            .and_then(|h| h.album_members.take())
            .unwrap_or_default();
        let rest: Vec<String> = members.into_iter().skip(1).collect();
        let mut after = self.at(&head);
        for m in &rest {
            if let Some(b) = self.bubbles.get_mut(m) {
                b.album_head = None;
            }
            if let Some(a) = after {
                self.items.insert(a + 1, Item::Msg(m.clone()));
                after = Some(a + 1);
            }
        }
        let mut out = vec![head];
        out.extend(rest);
        out
    }

    pub(super) fn regroup(&mut self, ids: &[String]) {
        let mut head: Option<String> = None;
        for id in ids {
            let Some(b) = self.bubbles.get(id) else {
                continue;
            };
            if !groups(&b.msg) {
                head = None;
            } else if let Some(h) = &head {
                if let Some(i) = self.at(id) {
                    self.items.remove(i);
                }
                self.join(h, id);
            } else {
                head = Some(id.clone());
            }
        }
    }
}
