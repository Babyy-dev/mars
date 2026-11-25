#![expect(
    clippy::unwrap_used,
    reason = "a test stops at the first value it didn't expect, at the line that met it"
)]

pub mod common;

use std::time::{Duration, SystemTime, UNIX_EPOCH};

use common::demo::{Follow, Home, MethodCall, SLACK, Setup, whatsapp};
use common::eventually;
use mars_core_proto::Role;
use serde_json::{Value, json};

const ALL: &str = "inbox.chats/all";
const YOU: &str = "inbox.chats/you";
const PEEK: &str = "inbox.chats/peek";
const OWN_VIEW: &str = "inbox.chats/Slack";
const SCHEDULED: &str = "inbox.thread/Slack/~scheduled";
const GENERAL_THREAD: &str = "inbox.thread/Slack/C0GENERAL";
const GENERAL_STATE: &str = "inbox.chat/Slack/C0GENERAL";
const OVERVIEW: &str = "inbox.overview";
const ACCOUNTS: &str = "inbox.accounts";
const GENERAL_ROW: &str = "Slack/C0GENERAL";
const LAUNCH: &str = "Launch checklist is in the doc :partyparrot: who takes QA?";
const AN_HOUR: i64 = 3600;

fn told(calls: &[MethodCall], member: &str, args: &str) -> bool {
    calls.iter().any(|c| c.member == member && c.args == args)
}

fn ok(ui: &mut Follow, verb: &str, args: Value) -> Value {
    ui.client
        .call(verb, args)
        .unwrap()
        .unwrap_or_else(|e| panic!("{verb}: {e:?}"))
}

fn refused(ui: &mut Follow, verb: &str, args: Value) -> String {
    ui.client.call(verb, args).unwrap().unwrap_err().code
}

fn now() -> i64 {
    let since = SystemTime::now().duration_since(UNIX_EPOCH).unwrap();
    i64::try_from(since.as_secs()).unwrap()
}

fn launch_id(ui: &mut Follow) -> String {
    let asked = json!({"service": "Slack", "method": "ListMessages", "args": ["C0GENERAL", 0, 40]});
    let answer = ok(ui, "inbox.call_method", asked);
    answer["result"]
        .as_array()
        .unwrap()
        .iter()
        .find(|m| m["text"] == LAUNCH)
        .unwrap()["id"]
        .as_str()
        .unwrap()
        .to_string()
}

fn chat_ids(ui: &Follow, topic: &str) -> Vec<String> {
    ui.ids(topic)
        .into_iter()
        .filter(|id| !id.starts_with('#'))
        .collect()
}

fn new_replies_bring_a_channel_into_all(ui: &mut Follow, setup: &Setup, launch: &str) {
    ui.client.sub(&[ALL, YOU, PEEK, OWN_VIEW]).unwrap().unwrap();
    ui.until(10, "the lists", |f| {
        chat_ids(f, ALL).contains(&GENERAL_ROW.to_string())
            && chat_ids(f, OWN_VIEW).len() == 9
            && chat_ids(f, YOU).contains(&GENERAL_ROW.to_string())
    });
    let listed = chat_ids(ui, ALL);
    assert!(
        listed.iter().all(|id| !id.starts_with("Slack/~")),
        "{listed:?}"
    );
    let general = ui.row(ALL, GENERAL_ROW);
    assert_eq!(
        (&general["count"], &general["for_you"]),
        (&json!("3"), &json!(true))
    );
    assert_eq!(general.get("thread_line"), None);
    assert_eq!(ui.row(OWN_VIEW, GENERAL_ROW)["count"], "2");
    assert_eq!(
        &chat_ids(ui, OWN_VIEW)[..3],
        ["Slack/~threads", "Slack/~activity", "Slack/~scheduled"]
    );
    setup.demo_does("reply");
    ui.until(5, "the reply's line", |f| {
        f.row(ALL, GENERAL_ROW)["thread_line"] == "Frank Miller: Done with my half :shipit:"
    });
    let general = ui.row(ALL, GENERAL_ROW);
    assert_eq!(
        general["opens"],
        json!({"chat": "C0GENERAL", "parent": launch, "message": ""})
    );
    assert_eq!(general["count"], "4");
    assert_eq!(chat_ids(ui, ALL)[0], GENERAL_ROW);
    ui.until(5, "first in the peek", |f| {
        chat_ids(f, PEEK).first().map(String::as_str) == Some(GENERAL_ROW)
            && f.row(PEEK, GENERAL_ROW)["thread_line"] == general["thread_line"]
    });
    let own = ui.row(OWN_VIEW, GENERAL_ROW);
    assert_eq!((own.get("thread_line"), &own["count"]), (None, &json!("2")));
    ui.client.unsub(&[ALL, YOU, PEEK, OWN_VIEW]).unwrap();
}

fn view_lines_say_their_keys_and_what_they_make(ui: &mut Follow, home: &Home) {
    ui.until(10, "both accounts", |f| {
        f.get(OVERVIEW)["views"]
            .as_array()
            .is_some_and(|views| views.iter().filter(|v| v.is_object()).count() == 4)
    });
    let lines = |f: &Follow| -> Vec<(Value, Value)> {
        f.get(OVERVIEW)["views"]
            .as_array()
            .unwrap()
            .iter()
            .filter(|v| v.is_object())
            .map(|v| (v["view"].clone(), v["key"].clone()))
            .collect()
    };
    assert_eq!(
        lines(ui),
        [
            (json!("you"), json!("`")),
            (json!("all"), json!("1")),
            (json!("Slack"), json!("2")),
            (json!("WhatsApp"), json!("3"))
        ]
    );
    let views = ui.get(OVERVIEW)["views"].clone();
    let slack = views
        .as_array()
        .unwrap()
        .iter()
        .find(|v| v["view"] == "Slack")
        .unwrap();
    assert_eq!(slack["finds"], true);
    assert_eq!(
        slack["creates"],
        json!([{"label": "New channel", "action": "new_channel"},
               {"label": "Browse channels", "action": "browse"}])
    );
    assert_eq!(views[0]["creates"], json!([]));
    assert_eq!(
        ok(ui, "inbox.order", json!({"services": ["WhatsApp"]})),
        json!({})
    );
    ui.until(5, "the new order", |f| {
        lines(f)[2] == (json!("WhatsApp"), json!("2"))
            && lines(f)[3] == (json!("Slack"), json!("3"))
    });
    ui.until(5, "the accounts page follows", |f| {
        let accounts = &f.get(ACCOUNTS)["accounts"];
        accounts[0]["name"] == "WhatsApp" && accounts[0]["key"] == "2" && accounts[1]["key"] == "3"
    });
    eventually(Duration::from_secs(5), || {
        home.saved_inbox()["order"] == json!(["WhatsApp"])
    });
    assert_eq!(refused(ui, "inbox.order", json!({})), "bad_request");
}

fn channel_verbs_reach_the_daemon(ui: &mut Follow, setup: &Setup) {
    let browsed = ok(
        ui,
        "inbox.browse",
        json!({"service": "Slack", "query": " r "}),
    );
    assert_eq!(
        browsed["rows"][0],
        json!({"chat": "C0RANDOM", "name": "random", "about": "Anything goes",
               "members_line": "42 members", "private": false})
    );
    ok(
        ui,
        "inbox.join",
        json!({"service": "Slack", "chat": "C0RANDOM"}),
    );
    let made = ok(
        ui,
        "inbox.create_channel",
        json!({"service": "Slack", "name": "tests", "private": true, "about": "For trying"}),
    );
    assert_eq!(made, json!({"chat": "G0TESTS"}));
    assert_eq!(
        refused(
            ui,
            "inbox.create_channel",
            json!({"service": "Slack", "name": " "})
        ),
        "bad_request"
    );
    ok(
        ui,
        "inbox.topic",
        json!({"service": "Slack", "chat": "C0GENERAL", "name": "general", "topic": "Ship it"}),
    );
    let calls = setup.calls();
    assert!(told(&calls, "Join", r#"("C0RANDOM",)"#), "{calls:?}");
    assert!(told(
        &calls,
        "CreateChannel",
        r#"("tests", true, "For trying")"#
    ));
    assert!(told(
        &calls,
        "DescribeGroup",
        r#"("C0GENERAL", "general", "Ship it")"#
    ));
}

fn messages_are_scheduled_and_huddles_open(ui: &mut Follow, setup: &Setup) {
    let at = now() + AN_HOUR;
    let scheduled = ok(
        ui,
        "inbox.schedule",
        json!({"service": "Slack", "chat": "C0GENERAL", "text": "Later", "at": at}),
    );
    let id = scheduled["id"].as_str().unwrap().to_string();
    ok(
        ui,
        "inbox.reschedule",
        json!({"service": "Slack", "id": id, "at": at + AN_HOUR}),
    );
    assert_eq!(
        refused(
            ui,
            "inbox.schedule",
            json!({"service": "Slack", "chat": "C0GENERAL", "text": "Late", "at": now() - 1}),
        ),
        "bad_request"
    );
    let link = ok(
        ui,
        "inbox.huddle",
        json!({"service": "Slack", "chat": "C0GENERAL"}),
    );
    assert_eq!(
        link,
        json!({"link": "https://app.slack.com/huddle/T0MADEUP/C0GENERAL"})
    );
    let calls = setup.calls();
    assert!(told(
        &calls,
        "ScheduleSend",
        &format!(r#"("C0GENERAL", "", "Later", int64 {at})"#)
    ));
    assert!(told(
        &calls,
        "Reschedule",
        &format!(r#"("{id}", int64 {})"#, at + AN_HOUR)
    ));
    ui.client
        .sub(&[GENERAL_THREAD, GENERAL_STATE])
        .unwrap()
        .unwrap();
    ui.until(5, "the chat state", |f| {
        f.get(GENERAL_STATE)["loading"] == false
    });
    assert_eq!(
        (
            &ui.get(GENERAL_STATE)["schedules"],
            &ui.get(GENERAL_STATE)["huddle"]
        ),
        (&json!(true), &json!(false))
    );
    ui.client.unsub(&[GENERAL_THREAD, GENERAL_STATE]).unwrap();
}

fn scheduled_rows_say_when_they_go(ui: &mut Follow) {
    ui.client.sub(&[SCHEDULED]).unwrap().unwrap();
    ui.until(10, "scheduled", |f| {
        f.get(SCHEDULED)
            .as_array()
            .is_some_and(|rows| rows.iter().filter(|r| r["type"] == "msg").count() >= 2)
    });
    let rows = ui.get(SCHEDULED);
    let later = rows
        .as_array()
        .unwrap()
        .iter()
        .find(|r| r["text"] == "Later")
        .unwrap();
    let goes = later["goes"].as_str().unwrap();
    assert!(
        goes.starts_with("Sends ") && goes.contains(" at "),
        "{goes}"
    );
    assert_eq!(later["opens"]["chat"], "C0GENERAL");
    ui.client.unsub(&[SCHEDULED]).unwrap();
}

#[test]
fn slack_threads_in_all_order_and_channels() {
    let setup = Setup::with(SLACK);
    let _whatsapp = setup.rt.block_on(whatsapp(&setup.bus.address));
    let home = Home::new("channels");
    let core = home.core(&setup, false);
    let mut ui = Follow::new(&core, Role::Ui, &[OVERVIEW, ACCOUNTS]);
    ui.until(10, "the account", |f| {
        f.get(OVERVIEW)["views"]
            .as_array()
            .is_some_and(|views| views.iter().any(|v| v["view"] == "Slack"))
    });
    let launch = launch_id(&mut ui);
    new_replies_bring_a_channel_into_all(&mut ui, &setup, &launch);
    view_lines_say_their_keys_and_what_they_make(&mut ui, &home);
    channel_verbs_reach_the_daemon(&mut ui, &setup);
    messages_are_scheduled_and_huddles_open(&mut ui, &setup);
    scheduled_rows_say_when_they_go(&mut ui);
}

#[test]
fn a_dev_core_browses_but_joins_nothing() {
    let setup = Setup::with(SLACK);
    let home = Home::new("channels-observing");
    let core = home.core(&setup, true);
    let mut ui = Follow::new(&core, Role::Ui, &[OVERVIEW]);
    ui.until(10, "the account", |f| {
        f.get(OVERVIEW)["views"]
            .as_array()
            .is_some_and(|views| views.iter().any(|v| v["view"] == "Slack"))
    });
    let browsed = ok(
        &mut ui,
        "inbox.browse",
        json!({"service": "Slack", "query": ""}),
    );
    assert_eq!(browsed["rows"].as_array().unwrap().len(), 2);
    for (verb, args) in [
        (
            "inbox.join",
            json!({"service": "Slack", "chat": "C0RANDOM"}),
        ),
        (
            "inbox.huddle",
            json!({"service": "Slack", "chat": "C0GENERAL"}),
        ),
        (
            "inbox.create_channel",
            json!({"service": "Slack", "name": "tests"}),
        ),
    ] {
        assert_eq!(refused(&mut ui, verb, args), "denied", "{verb}");
    }
    ok(&mut ui, "inbox.order", json!({"services": ["Slack"]}));
    assert_eq!(home.saved_inbox(), Value::Null);
    let calls = setup.calls();
    let acting = ["Join", "HuddleLink", "CreateChannel"];
    assert!(
        calls.iter().all(|c| !acting.contains(&c.member.as_str())),
        "{calls:?}"
    );
}
