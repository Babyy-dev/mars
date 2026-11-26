#![expect(
    clippy::unwrap_used,
    reason = "a test stops at the first value it didn't expect, at the line that met it"
)]

pub mod common;

use std::time::{Duration, Instant};

use common::Core;
use mars_core_proto::client::Client;
use mars_core_proto::mirror::Mirror;
use mars_core_proto::{FromCore, Role, ToCore};
use serde_json::{Value, json};

const LIST: &str = "test.list";
const ROWS: u64 = 100_000;
const ROW_FILLER: u64 = 400;
const WHOLE_LIST_WAIT: Duration = Duration::from_secs(30);

fn publish_rows(actor: &mut Client, from: u64, n: u64) {
    actor
        .call(
            "test.rows",
            json!({"from": from, "n": n, "size": ROW_FILLER}),
        )
        .unwrap()
        .unwrap();
}

fn ids_are(rows: &[Value], from: u64, n: u64) -> bool {
    rows.len() == usize::try_from(n).unwrap()
        && rows
            .first()
            .is_some_and(|row| row["id"] == format!("r{from}"))
        && rows
            .last()
            .is_some_and(|row| row["id"] == format!("r{}", from + n - 1))
}

fn mirror_until(client: &mut Client, mirror: &mut Mirror, mut done: impl FnMut(&[Value]) -> bool) {
    let deadline = Instant::now() + WHOLE_LIST_WAIT;
    loop {
        let left = deadline.saturating_duration_since(Instant::now());
        assert!(!left.is_zero(), "the list never arrived whole");
        let msg = client
            .recv_timeout(left)
            .expect("every line fits the reader's limit")
            .expect("a message in time");
        assert!(!matches!(msg, FromCore::Bye { .. }), "core said {msg:?}");
        mirror
            .apply(&msg)
            .expect("every part and op lands without a gap");
        if mirror
            .get(LIST)
            .and_then(Value::as_array)
            .is_some_and(|rows| done(rows))
        {
            return;
        }
    }
}

#[test]
fn a_list_far_over_the_line_limit_reaches_a_subscriber_whole() {
    let core = Core::start(&[]);
    let mut actor = core.client(Role::Ctl);
    publish_rows(&mut actor, 0, ROWS);
    let mut client = core.client(Role::Ctl);
    client.sub(&[LIST]).unwrap().unwrap();
    let mut mirror = Mirror::new();
    mirror_until(&mut client, &mut mirror, |rows| ids_are(rows, 0, ROWS));
    assert!(actor.call("core.ping", json!({})).unwrap().is_ok());
}

#[test]
fn a_whole_new_big_list_and_a_small_change_after_it_both_arrive() {
    let core = Core::start(&[]);
    let mut actor = core.client(Role::Ctl);
    let mut client = core.client(Role::Ctl);
    client.sub(&[LIST]).unwrap().unwrap();
    let mut mirror = Mirror::new();
    publish_rows(&mut actor, 0, ROWS);
    mirror_until(&mut client, &mut mirror, |rows| ids_are(rows, 0, ROWS));
    publish_rows(&mut actor, ROWS, ROWS);
    mirror_until(&mut client, &mut mirror, |rows| ids_are(rows, ROWS, ROWS));
    publish_rows(&mut actor, ROWS, ROWS - 1);
    mirror_until(&mut client, &mut mirror, |rows| {
        rows.len() == usize::try_from(ROWS - 1).unwrap()
    });
}

#[test]
fn leaving_a_big_list_drops_the_parts_not_yet_sent() {
    let core = Core::start(&[]);
    let mut actor = core.client(Role::Ctl);
    publish_rows(&mut actor, 0, ROWS);
    let mut client = core.client(Role::Ctl);
    client
        .send(&ToCore::Sub {
            id: None,
            topics: vec![LIST.into()],
        })
        .unwrap();
    client.unsub(&[LIST]).unwrap();
    assert!(client.call("core.ping", json!({})).unwrap().is_ok());
    let mut parts = 0;
    while let Some(msg) = client.recv_timeout(Duration::from_millis(200)).unwrap() {
        if matches!(&msg, FromCore::Snap { topic, .. } | FromCore::Rows { topic, .. } if topic == LIST)
        {
            parts += 1;
        }
    }
    assert!(parts < 40, "{parts} parts came after leaving the list");
}

#[test]
fn a_reader_behind_on_a_big_list_gets_the_newest_list_not_every_one_between() {
    let core = Core::start(&[]);
    let mut actor = core.client(Role::Ctl);
    publish_rows(&mut actor, 0, ROWS);
    let mut client = core.client(Role::Ctl);
    client
        .send(&ToCore::Sub {
            id: None,
            topics: vec![LIST.into()],
        })
        .unwrap();
    let mut mirror = Mirror::new();
    let mut snaps = 0;
    let deadline = Instant::now() + WHOLE_LIST_WAIT;
    while !mirror
        .get(LIST)
        .and_then(Value::as_array)
        .is_some_and(|rows| ids_are(rows, 3 * ROWS, ROWS))
    {
        let left = deadline.saturating_duration_since(Instant::now());
        let msg = client.recv_timeout(left).unwrap().unwrap();
        assert!(!matches!(msg, FromCore::Bye { .. }), "core said {msg:?}");
        mirror.apply(&msg).unwrap();
        if matches!(&msg, FromCore::Snap { topic, .. } if topic == LIST) {
            snaps += 1;
            if snaps == 1 {
                for round in 1..=3 {
                    publish_rows(&mut actor, round * ROWS, ROWS);
                }
            }
        }
    }
    assert!(snaps <= 2, "{snaps} whole lists were sent for one reader");
}
