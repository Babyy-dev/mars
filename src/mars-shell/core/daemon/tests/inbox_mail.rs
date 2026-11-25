#![expect(
    clippy::unwrap_used,
    reason = "a test stops at the first value it didn't expect, at the line that met it"
)]
#![expect(
    clippy::used_underscore_binding,
    reason = "zbus's interface macro passes on the fake's arguments it ignores"
)]
#![expect(
    clippy::too_many_arguments,
    clippy::needless_pass_by_value,
    reason = "the fake takes SaveDraft's and Compose's arguments as the bus hands them over"
)]
#![expect(
    clippy::unused_self,
    reason = "the fake's properties are fixed, but zbus serves them from the object"
)]

pub mod common;

use std::collections::HashMap;
use std::sync::{Arc, Mutex};

use common::demo::Follow;
use common::{Bus, BusKind, Core, LONG_WAIT, eventually};
use mars_core_proto::Role;
use mars_core_proto::topic;
use serde_json::{Value, json};
use zbus::object_server::SignalEmitter;
use zbus::zvariant::{OwnedValue, Value as BusValue};

type Log = Arc<Mutex<Vec<String>>>;
type Dict = HashMap<String, OwnedValue>;

const ADDRESS: &str = "you@example.com";
const THREAD: &str = "7001";
const ARCHIVED: &str = "7002";
const NEW_MAIL_THREAD: &str = "7003";
const NEW_DRAFT_THREAD: &str = "7004";
const LABEL: &str = "Work/Clients";
const FOLDERS: &str = "inbox.folders/Gmail";
const MAIL_ROWS: &str = "inbox.thread/Gmail/7001";
const MAIL_CHAT: &str = "inbox.chat/Gmail/7001";
const LABELLED: &str = "inbox.chats/Gmail/80/folder/1000";
const REFUSED_SAVE: &str = "fail";
const NEWEST: i64 = 1_794_729_600;
const A_DAY_EARLIER: i64 = NEWEST - 86_400;

struct Gmail {
    log: Log,
}

fn bus_value<'v>(value: impl Into<BusValue<'v>>) -> OwnedValue {
    OwnedValue::try_from(value.into()).unwrap()
}

fn dict(fields: Vec<(&str, OwnedValue)>) -> Dict {
    fields
        .into_iter()
        .map(|(key, value)| (key.to_string(), value))
        .collect()
}

fn thread(id: &str, archived: bool, labels: Vec<&str>, draft: &str) -> Dict {
    dict(vec![
        ("id", bus_value(id)),
        ("kind", bus_value("mail")),
        ("group", bus_value(true)),
        ("name", bus_value("Quarterly numbers")),
        ("last", bus_value("Alice: see below")),
        (
            "ts",
            bus_value(if archived { A_DAY_EARLIER } else { NEWEST }),
        ),
        ("archived", bus_value(archived)),
        ("labels", bus_value(labels)),
        ("draft", bus_value(draft)),
    ])
}

fn mail(id: &str, quote: &str, quote_html: &str) -> Dict {
    dict(vec![
        ("id", bus_value(id)),
        ("kind", bus_value("mail")),
        ("sender", bus_value("alice@example.com")),
        ("name", bus_value("Alice")),
        ("me", bus_value(false)),
        ("ts", bus_value(NEWEST)),
        ("text", bus_value("See below")),
        ("title", bus_value("Quarterly numbers")),
        ("status", bus_value(0_u32)),
        ("html", bus_value("")),
        ("quote", bus_value(quote)),
        ("quote_html", bus_value(quote_html)),
        ("to", bus_value(vec![ADDRESS])),
        ("cc", bus_value(Vec::<String>::new())),
        (
            "attachments",
            bus_value(Vec::<(String, String, u64)>::new()),
        ),
    ])
}

impl Gmail {
    fn said(&self, call: String) {
        self.log.lock().unwrap().push(call);
    }
}

#[zbus::interface(name = "org.mars.Inbox1")]
impl Gmail {
    fn list_chats(&self, _limit: u32, _search: &str) -> Vec<Dict> {
        self.said("ListChats".into());
        vec![thread(THREAD, false, vec![LABEL], "Sounds good")]
    }
    fn get_chat(&self, chat: &str) -> Dict {
        self.said("GetChat".into());
        thread(chat, false, vec![LABEL], "Sounds good")
    }
    fn list_messages(&self, _chat: &str, _before: i64, _limit: u32) -> Vec<Dict> {
        self.said("ListMessages".into());
        vec![
            mail(
                "<a1@example.com>",
                "On Mon, Alice wrote:\n> https://example.com/q3",
                "",
            ),
            mail(
                "<a2@example.com>",
                "Earlier",
                "<blockquote>Earlier</blockquote>",
            ),
            mail("<a3@example.com>", "", ""),
        ]
    }
    fn folders(&self) -> Vec<(u32, String, u32)> {
        self.said("Folders".into());
        vec![
            (1, "Starred".into(), 0),
            (3, "Drafts".into(), 1),
            (1000, LABEL.into(), 2),
        ]
    }
    fn list_folder(&self, folder: u32, limit: u32) -> Vec<Dict> {
        self.said(format!("ListFolder {folder} {limit}"));
        vec![thread(ARCHIVED, true, vec![LABEL], "")]
    }
    fn find_chats(&self, query: &str, limit: u32) -> Vec<Dict> {
        self.said(format!("FindChats {query} {limit}"));
        vec![
            thread(THREAD, false, vec![LABEL], "Sounds good"),
            thread(ARCHIVED, true, vec![], ""),
        ]
    }
    fn people(&self, query: &str, limit: u32) -> Vec<(String, String)> {
        self.said(format!("People {query} {limit}"));
        let mut people = vec![
            ("Alice Jones".to_string(), "alice@example.com".to_string()),
            (String::new(), "frank@example.com".to_string()),
        ];
        people.extend((0..8).map(|n| (format!("P{n}"), format!("p{n}@example.com"))));
        people
    }
    fn draft(&self, chat: &str) -> Dict {
        self.said(format!("Draft {chat}"));
        dict(vec![
            ("message", bus_value("<a1@example.com>")),
            ("everyone", bus_value(true)),
            ("to", bus_value(vec!["Alice <alice@example.com>"])),
            ("cc", bus_value(Vec::<String>::new())),
            ("bcc", bus_value(Vec::<String>::new())),
            ("subject", bus_value("Re: Quarterly numbers")),
            ("text", bus_value("Sounds good")),
            ("files", bus_value(Vec::<String>::new())),
        ])
    }
    fn label(&self, chat: &str, label: &str, on: bool) {
        self.said(format!("Label {chat} {label} {on}"));
    }
    fn save_draft(
        &self,
        chat: &str,
        message: &str,
        everyone: bool,
        to: Vec<String>,
        cc: Vec<String>,
        bcc: Vec<String>,
        subject: &str,
        text: &str,
        files: Vec<String>,
    ) -> zbus::fdo::Result<String> {
        self.said(format!(
            "SaveDraft {chat} {message} {everyone} {to:?} {cc:?} {bcc:?} {subject} {text} {files:?}"
        ));
        if text == REFUSED_SAVE {
            return Err(zbus::fdo::Error::Failed("Gmail didn't take it".into()));
        }
        Ok(if chat.is_empty() {
            NEW_DRAFT_THREAD.into()
        } else {
            chat.into()
        })
    }
    fn drop_draft(&self, chat: &str) {
        self.said(format!("DropDraft {chat}"));
    }
    fn compose(
        &self,
        to: Vec<String>,
        cc: Vec<String>,
        bcc: Vec<String>,
        subject: &str,
        text: &str,
        files: Vec<String>,
        chat: &str,
    ) -> String {
        self.said(format!(
            "Compose {to:?} {cc:?} {bcc:?} {subject} {text} {files:?} {chat}"
        ));
        NEW_MAIL_THREAD.into()
    }
    #[zbus(signal)]
    async fn chat_changed(emitter: &SignalEmitter<'_>, chat: Dict) -> zbus::Result<()>;
    #[zbus(property)]
    fn state(&self) -> String {
        "connected".into()
    }
    #[zbus(property)]
    fn unread(&self) -> u32 {
        0
    }
    #[zbus(property)]
    fn account(&self) -> String {
        ADDRESS.into()
    }
    #[zbus(property)]
    fn pairing_code(&self) -> String {
        String::new()
    }
    #[zbus(property)]
    fn call(&self) -> Dict {
        HashMap::new()
    }
}

struct Running {
    _bus: Bus,
    rt: tokio::runtime::Runtime,
    gmail: zbus::Connection,
    log: Log,
    core: Core,
}

impl Running {
    fn start(core_args: &[&str]) -> Running {
        let bus = Bus::start(BusKind::Session);
        let rt = tokio::runtime::Builder::new_multi_thread()
            .worker_threads(1)
            .enable_all()
            .build()
            .unwrap();
        let log: Log = Arc::default();
        let gmail = rt.block_on(async {
            zbus::connection::Builder::address(bus.address.as_str())
                .unwrap()
                .name("org.mars.Inbox.Gmail")
                .unwrap()
                .serve_at(
                    "/org/mars/Inbox",
                    Gmail {
                        log: Arc::clone(&log),
                    },
                )
                .unwrap()
                .build()
                .await
                .unwrap()
        });
        let mut args = vec!["--modules", "inbox"];
        args.extend(core_args);
        let core = Core::start_with(
            &args,
            &[
                ("DBUS_SESSION_BUS_ADDRESS", bus.address.as_str()),
                ("MARS_CORE_LOG", "info"),
            ],
        );
        let running = Running {
            _bus: bus,
            rt,
            gmail,
            log,
            core,
        };
        eventually(LONG_WAIT, || running.called("ListChats") > 0);
        running
    }

    fn called(&self, prefix: &str) -> usize {
        self.log
            .lock()
            .unwrap()
            .iter()
            .filter(|call| call.starts_with(prefix))
            .count()
    }

    fn calls(&self) -> Vec<String> {
        self.log.lock().unwrap().clone()
    }

    fn chat_changed(&self, chat: Dict) {
        self.rt.block_on(async {
            let iface = self
                .gmail
                .object_server()
                .interface::<_, Gmail>("/org/mars/Inbox")
                .await
                .unwrap();
            Gmail::chat_changed(iface.signal_emitter(), chat)
                .await
                .unwrap();
        });
    }

    fn ask(&self, verb: &str, args: Value) -> Result<Value, mars_core_proto::client::CallError> {
        self.core.client(Role::Ui).call(verb, args).unwrap()
    }
}

#[test]
fn gmail_reads_folders_finds_quotes_and_people() {
    let gmail = Running::start(&["--observe"]);
    let find = topic::join(
        "inbox.chats",
        &["Gmail", "2", "find", "from:alice has:attachment"],
    );
    let mut ui = Follow::new(
        &gmail.core,
        Role::Ui,
        &[
            "inbox.overview",
            FOLDERS,
            &find,
            LABELLED,
            MAIL_ROWS,
            MAIL_CHAT,
        ],
    );
    the_gmail_view_finds_and_composes(&mut ui);
    the_folders_start_with_the_inbox(&mut ui);
    a_find_lists_what_gmail_answered(&gmail, &mut ui, &find);
    a_label_lists_archived_threads_and_keeps_them(&gmail, &mut ui);
    a_mail_carries_its_trimmed_quote(&mut ui);
    the_threads_labels_follow_the_chat(&gmail, &mut ui);
    people_are_at_most_eight_lines(&gmail);
    mail_verbs_are_gmails_and_drafts_need_a_core_that_acts(&gmail);
    let called = gmail.calls();
    assert!(
        called.iter().all(
            |call| !["Label", "SaveDraft", "DropDraft", "Compose", "Draft"]
                .iter()
                .any(|acting| call.starts_with(acting))
        ),
        "core called {called:?}"
    );
}

fn the_gmail_view_finds_and_composes(ui: &mut Follow) {
    ui.until(5, "the Gmail view", |f| {
        f.get("inbox.overview")["views"]
            .as_array()
            .is_some_and(|views| views.iter().any(|view| view["view"] == "Gmail"))
    });
    let views = ui.get("inbox.overview")["views"].clone();
    let gmail = views
        .as_array()
        .unwrap()
        .iter()
        .find(|view| view["view"] == "Gmail")
        .unwrap();
    assert_eq!(
        (&gmail["finds"], &gmail["compose"]),
        (&json!(true), &json!(true))
    );
    assert_eq!(
        (&views[1]["finds"], &views[1]["compose"]),
        (&json!(false), &json!(false))
    );
}

fn the_folders_start_with_the_inbox(ui: &mut Follow) {
    ui.until(5, "folders", |f| f.ids(FOLDERS).len() == 4);
    let pills: Vec<(Value, Value, Value)> = ui
        .get(FOLDERS)
        .as_array()
        .unwrap()
        .iter()
        .map(|row| {
            (
                row["key"].clone(),
                row["name"].clone(),
                row["label"].clone(),
            )
        })
        .collect();
    assert_eq!(
        pills,
        [
            (json!(0), json!("Inbox"), json!(false)),
            (json!(1), json!("Starred"), json!(false)),
            (json!(3), json!("Drafts"), json!(false)),
            (json!(1000), json!(LABEL), json!(true)),
        ]
    );
}

fn a_find_lists_what_gmail_answered(gmail: &Running, ui: &mut Follow, find: &str) {
    ui.until(5, "found", |f| {
        f.ids(find) == ["Gmail/7001", "Gmail/7002", "#more"]
    });
    assert_eq!(gmail.called("FindChats from:alice has:attachment 2"), 1);
    assert_eq!(ui.row(find, "Gmail/7001")["draft"], "Sounds good");
    assert_eq!(ui.row(find, "Gmail/7002")["archived"], true);
    let mut stranger = thread("7009", false, vec![], "");
    stranger.insert("ts".into(), bus_value(NEWEST + 86_400));
    gmail.chat_changed(stranger);
    let mut changed = thread(ARCHIVED, true, vec![LABEL], "");
    changed.insert("last".into(), bus_value("Frank: and one more"));
    gmail.chat_changed(changed);
    ui.until(5, "changed in place", |f| {
        f.row(find, "Gmail/7002")["line"] == "Frank: and one more"
    });
    assert_eq!(ui.ids(find), ["Gmail/7001", "Gmail/7002", "#more"]);
    assert_eq!(gmail.called("FindChats"), 1);
}

fn a_label_lists_archived_threads_and_keeps_them(gmail: &Running, ui: &mut Follow) {
    ui.until(5, "the label's threads", |f| {
        f.row(LABELLED, "Gmail/7002")["line"] == "Frank: and one more"
    });
    assert_eq!(ui.ids(LABELLED), ["Gmail/7002"]);
    assert_eq!(gmail.called("ListFolder 1000 80"), 1);
}

fn a_mail_carries_its_trimmed_quote(ui: &mut Follow) {
    ui.until(10, "mail", |f| {
        f.row(MAIL_ROWS, "<a3@example.com>").is_object()
    });
    let quote = |id: &str| ui.row(MAIL_ROWS, id)["mail"]["quote"].clone();
    assert_eq!(
        quote("<a1@example.com>"),
        "On Mon, Alice wrote:<br>&gt; \
         <a href=\"https://example.com/q3\">https://example.com/q3</a>"
    );
    assert_eq!(
        quote("<a2@example.com>"),
        "<blockquote>Earlier</blockquote>"
    );
    assert_eq!(quote("<a3@example.com>"), "");
}

fn the_threads_labels_follow_the_chat(gmail: &Running, ui: &mut Follow) {
    ui.until(5, "labels", |f| {
        f.get(MAIL_CHAT)["labels"] == json!([LABEL])
    });
    gmail.chat_changed(thread(THREAD, false, vec![LABEL, "Travel"], ""));
    ui.until(5, "labels changed", |f| {
        f.get(MAIL_CHAT)["labels"] == json!([LABEL, "Travel"])
    });
    assert_eq!(ui.get(MAIL_CHAT)["chat"]["draft"], "");
}

fn people_are_at_most_eight_lines(gmail: &Running) {
    let people = gmail
        .ask("inbox.people", json!({"service": "Gmail", "query": "a"}))
        .unwrap();
    let people = people.as_array().unwrap();
    assert_eq!(people.len(), 8);
    assert_eq!(
        people[0],
        json!({"name": "Alice Jones", "address": "alice@example.com",
               "line": "Alice Jones <alice@example.com>"})
    );
    assert_eq!(
        people[1],
        json!({"name": "", "address": "frank@example.com", "line": "frank@example.com"})
    );
    assert_eq!(gmail.called("People a 8"), 1);
}

fn mail_verbs_are_gmails_and_drafts_need_a_core_that_acts(gmail: &Running) {
    let refused = gmail
        .ask(
            "inbox.label",
            json!({"service": "WhatsApp", "chat": "alice@s.whatsapp.net", "label": LABEL, "on": true}),
        )
        .unwrap_err();
    assert_eq!(
        (refused.code.as_str(), refused.msg.as_str()),
        ("unavailable", "WhatsApp can't")
    );
    for verb in [
        "inbox.draft",
        "inbox.save_draft",
        "inbox.label",
        "inbox.compose",
    ] {
        let refused = gmail
            .ask(verb, json!({"service": "Gmail", "chat": THREAD}))
            .unwrap_err();
        assert_eq!(refused.code, "denied", "{verb}");
    }
}

#[test]
fn gmail_labels_drafts_and_new_mail_reach_the_daemon() {
    let gmail = Running::start(&[]);
    let labelled = gmail
        .ask(
            "inbox.label",
            json!({"service": "Gmail", "chat": THREAD, "label": LABEL, "on": false}),
        )
        .unwrap();
    assert_eq!(labelled, json!({"result": null}));
    assert_eq!(gmail.called("Label 7001 Work/Clients false"), 1);

    let draft = gmail
        .ask("inbox.draft", json!({"service": "Gmail", "chat": THREAD}))
        .unwrap();
    assert_eq!(
        (&draft["message"], &draft["everyone"], &draft["text"]),
        (
            &json!("<a1@example.com>"),
            &json!(true),
            &json!("Sounds good")
        )
    );

    a_draft_is_saved_and_dropped(&gmail);
    a_new_mail_is_sent(&gmail);
}

fn a_draft_is_saved_and_dropped(gmail: &Running) {
    let saved = gmail
        .ask(
            "inbox.save_draft",
            json!({"service": "Gmail", "chat": "", "message": "", "everyone": false,
                   "to": ["Alice <alice@example.com>"], "cc": [], "bcc": ["bo@example.com"],
                   "subject": "Plans", "text": "Shall we", "files": []}),
        )
        .unwrap();
    assert_eq!(saved, json!({"chat": NEW_DRAFT_THREAD}));
    assert_eq!(
        gmail.called(
            "SaveDraft   false [\"Alice <alice@example.com>\"] [] [\"bo@example.com\"] Plans Shall we []"
        ),
        1
    );
    let refused = gmail
        .ask(
            "inbox.save_draft",
            json!({"service": "Gmail", "chat": NEW_DRAFT_THREAD, "text": REFUSED_SAVE}),
        )
        .unwrap_err();
    assert_eq!(
        (refused.code.as_str(), refused.msg.as_str()),
        ("failed", "Gmail didn't take it")
    );
    assert!(
        gmail
            .core
            .log()
            .contains("a draft change didn't reach the account: Gmail didn't take it")
    );
    let dropped = gmail
        .ask(
            "inbox.drop_draft",
            json!({"service": "Gmail", "chat": NEW_DRAFT_THREAD}),
        )
        .unwrap();
    assert_eq!(dropped, json!({"result": null}));
    assert_eq!(gmail.called("DropDraft 7004"), 1);
}

fn a_new_mail_is_sent(gmail: &Running) {
    let sent = gmail
        .ask(
            "inbox.compose",
            json!({"service": "Gmail", "to": ["alice@example.com"], "cc": ["Bo <bo@example.com>"],
                   "subject": "Plans", "text": "Shall we", "files": ["/tmp/plan.pdf"],
                   "chat": NEW_DRAFT_THREAD}),
        )
        .unwrap();
    assert_eq!(sent, json!({"chat": NEW_MAIL_THREAD}));
    assert_eq!(
        gmail.called(
            "Compose [\"alice@example.com\"] [\"Bo <bo@example.com>\"] [] Plans Shall we [\"/tmp/plan.pdf\"] 7004"
        ),
        1
    );
    let refused = gmail
        .ask(
            "inbox.compose",
            json!({"service": "Gmail", "subject": "Plans", "text": "Shall we"}),
        )
        .unwrap_err();
    assert_eq!(refused.code, "bad_request");
    assert_eq!(gmail.called("Compose"), 1);
}
