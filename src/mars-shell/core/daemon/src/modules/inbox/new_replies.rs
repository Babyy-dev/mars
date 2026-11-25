use serde_json::json;

use super::chats::Chat;
use super::look::{self, int, text};

pub(super) fn dress(chat: &mut Chat) {
    if !look::has_new_replies(chat) {
        return;
    }
    let unread = int(chat.get("unread")) + int(chat.get("replies_unread"));
    chat.insert("unread".into(), unread.into());
    let replies_ts = int(chat.get("replies_ts"));
    if replies_ts <= int(chat.get("ts")) {
        return;
    }
    let line = look::plain(text(chat, "replies_line"));
    let opens =
        json!({"chat": text(chat, "id"), "parent": text(chat, "replies_parent"), "message": ""});
    chat.insert("ts".into(), replies_ts.into());
    chat.insert("thread_line".into(), line.into());
    chat.insert("opens".into(), opens);
}

#[cfg(test)]
mod tests {
    use serde_json::{Value, json};

    use super::*;

    fn chat(fields: &Value) -> Chat {
        let mut made = json!({"service": "Slack", "id": "C0GENERAL", "kind": "channel", "group": true,
                              "ts": 1000, "unread": 0, "last": "Frank: hello"});
        for (k, v) in fields.as_object().unwrap() {
            made[k] = v.clone();
        }
        made.as_object().unwrap().clone()
    }

    #[test]
    fn a_newer_reply_lifts_the_row_and_says_where_it_opens() {
        let mut lifted = chat(
            &json!({"unread": 2, "replies_unread": 3, "replies_ts": 2000,
                                     "replies_line": "Alice: *done* with it", "replies_parent": "99.1"}),
        );
        dress(&mut lifted);
        assert_eq!(lifted["ts"], 2000);
        assert_eq!(lifted["unread"], 5);
        assert_eq!(lifted["thread_line"], "Alice: done with it");
        assert_eq!(
            lifted["opens"],
            json!({"chat": "C0GENERAL", "parent": "99.1", "message": ""})
        );
    }

    #[test]
    fn an_older_reply_only_adds_to_the_count() {
        let mut kept = chat(&json!({"unread": 1, "replies_unread": 1, "replies_ts": 500,
                                   "replies_line": "Alice: done", "replies_parent": "99.1"}));
        dress(&mut kept);
        assert_eq!((&kept["ts"], &kept["unread"]), (&json!(1000), &json!(2)));
        assert_eq!(kept.get("thread_line"), None);
        assert_eq!(kept.get("opens"), None);
    }

    #[test]
    fn no_new_replies_leaves_the_chat_as_it_is() {
        let before = chat(&json!({"replies_unread": 0, "replies_ts": 0}));
        let mut after = before.clone();
        dress(&mut after);
        assert_eq!(after, before);
    }

    #[test]
    fn new_replies_bring_a_quiet_channel_into_all_and_for_you() {
        let quiet = chat(&json!({"unread": 4}));
        assert!(!look::shown_beyond_its_account(&quiet));
        assert!(!look::for_you(&quiet));
        let replied = chat(&json!({"unread": 4, "replies_unread": 1, "replies_ts": 2000}));
        assert!(look::shown_beyond_its_account(&replied));
        assert!(look::for_you(&replied));
        let muted = chat(&json!({"muted": true, "replies_unread": 1, "replies_ts": 2000}));
        assert!(look::for_you(&muted));
    }

    #[test]
    fn listed_elsewhere_chats_stay_in_their_account() {
        for kind in ["threads", "activity", "scheduled"] {
            let listed = chat(&json!({"id": format!("~{kind}"), "kind": kind, "unread": 3,
                                     "replies_unread": 2, "pinned": true}));
            assert!(!look::shown_beyond_its_account(&listed), "{kind}");
        }
        let dm = chat(&json!({"id": "D0ALICE", "kind": "dm", "group": false}));
        assert!(look::shown_beyond_its_account(&dm));
    }
}
