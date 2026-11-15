#![expect(
    clippy::unwrap_used,
    reason = "a test stops at the first value it didn't expect, at the line that met it"
)]

pub mod common;

use std::fmt::Write;
use std::fs;
use std::path::Path;
use std::path::PathBuf;

use common::{Core, LONG_WAIT, eventually};
use jiff::civil::Date;
use jiff::tz::TimeZone;
use mars_core_proto::FromCore;
use mars_core_proto::Role;
use mars_core_proto::client::Client;
use serde_json::Value;
use serde_json::json;
use sha2::Digest;

const WORK_URL: &str = "https://calendar.google.com/calendar/ical/secret-a/basic.ics";
const HOME_URL: &str = "webcal://example.org/secret-b.ics";
const HOME_URL_AS_FETCHED: &str = "https://example.org/secret-b.ics";

struct Event<'title> {
    start: String,
    end: String,
    title: &'title str,
}

fn scratch(name: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!("mars-core-cal-{}-{name}", std::process::id()));
    fs::remove_dir_all(&dir).ok();
    fs::create_dir_all(&dir).unwrap();
    dir
}

fn cache_name(url: &str) -> String {
    let mut hex = String::new();
    for byte in sha2::Sha256::digest(url.as_bytes()) {
        write!(hex, "{byte:02x}").unwrap();
    }
    format!("{}.ics", &hex[..24])
}

fn floating_time(day: Date, hours_minutes: &str) -> String {
    format!("{}T{hours_minutes}00", day.strftime("%Y%m%d"))
}

fn event(day: Date, from: &str, to: &str, title: &'static str) -> Event<'static> {
    Event {
        start: floating_time(day, from),
        end: floating_time(day, to),
        title,
    }
}

fn ics(events: &[Event]) -> String {
    let mut text =
        String::from("BEGIN:VCALENDAR\r\nVERSION:2.0\r\nX-WR-CALNAME:me@example.com\r\n");
    for Event { start, end, title } in events {
        write!(
            text,
            "BEGIN:VEVENT\r\nUID:{title}\r\nDTSTART:{start}\r\nDTEND:{end}\r\nSUMMARY:{title}\r\nEND:VEVENT\r\n"
        )
        .unwrap();
    }
    text.push_str("END:VCALENDAR\r\n");
    text
}

fn write_config(config: &Path) {
    fs::create_dir_all(config.join("mars")).unwrap();
    fs::write(
        config.join("mars/calendars"),
        format!("# calendars\n{WORK_URL} purple Work\n{HOME_URL} Home\n"),
    )
    .unwrap();
}

fn write_cached(cache: &Path, url: &str, events: &[Event]) {
    fs::write(
        cache.join("mars/calendars").join(cache_name(url)),
        ics(events),
    )
    .unwrap();
}

fn snap_of(client: &mut Client, topic: &str) -> Value {
    client.sub(&[topic]).unwrap().unwrap();
    loop {
        if let FromCore::Snap {
            topic: snapped,
            data,
            ..
        } = client.recv().unwrap()
            && snapped == topic
        {
            client.unsub(&[topic]).ok();
            return data.into_owned();
        }
    }
}

fn titles(rows: &Value) -> Vec<String> {
    rows.as_array()
        .unwrap()
        .iter()
        .map(|row| row["title"].as_str().unwrap().to_string())
        .collect()
}

fn calendar_summary(calendar: &Value) -> Value {
    json!([calendar["name"], calendar["color"], calendar["where"]])
}

fn assert_lists_both_calendars(client: &mut Client) {
    let list = snap_of(client, "calendar.list");
    assert_eq!(list.as_array().unwrap().len(), 2);
    assert_eq!(
        calendar_summary(&list[0]),
        json!(["Work", "purple", "Google"])
    );
    assert_eq!(
        calendar_summary(&list[1]),
        json!(["Home", "purple", "example.org"])
    );
}

fn write_timer_due(core: &Core, tz: &TimeZone, due_at: jiff::civil::DateTime) {
    let due = tz
        .to_ambiguous_zoned(due_at)
        .compatible()
        .unwrap()
        .timestamp()
        .as_second();
    fs::create_dir_all(core.dir.join("state/mars")).unwrap();
    fs::write(
        core.dir.join("state/mars/timers.json"),
        format!(r#"[{{"id": "t1", "due": {due}, "kind": "timer", "label": "", "length": 600}}]"#),
    )
    .unwrap();
}

fn assert_links_stay_in_core(client: &mut Client, agenda_topic: &str) {
    for topic in ["calendar", "calendar.list", agenda_topic] {
        let text = snap_of(client, topic).to_string();
        assert!(!text.contains("secret"), "{topic}: {text}");
    }
}

fn assert_acting_is_denied(client: &mut Client) {
    for verb in [
        "calendar.add",
        "calendar.remove",
        "calendar.refresh",
        "calendar.join",
    ] {
        assert_eq!(
            client
                .call(verb, json!({"url": WORK_URL}))
                .unwrap()
                .unwrap_err()
                .code,
            "denied",
            "{verb}"
        );
    }
}

#[test]
fn agenda_from_the_cache_without_the_links() {
    let config = scratch("config");
    let cache = scratch("cache");
    let tz = TimeZone::system();
    let today = jiff::Timestamp::now().to_zoned(tz.clone()).date();
    let tomorrow = today.tomorrow().unwrap();
    write_config(&config);
    fs::create_dir_all(cache.join("mars/calendars")).unwrap();
    write_cached(
        &cache,
        WORK_URL,
        &[
            event(tomorrow, "0900", "1000", "Standup"),
            event(tomorrow, "0700", "0730", "Early"),
        ],
    );
    let core = Core::start_with(
        &["--modules", "calendar", "--observe"],
        &[
            ("XDG_CONFIG_HOME", config.to_str().unwrap()),
            ("XDG_CACHE_HOME", cache.to_str().unwrap()),
        ],
    );
    let mut client = core.client(Role::Ui);
    eventually(LONG_WAIT, || {
        snap_of(&mut client, "calendar")["loading"] == false
    });
    assert_lists_both_calendars(&mut client);

    let topic = format!("calendar.events/{today}/{}", tomorrow.tomorrow().unwrap());
    let mut follower = core.client(Role::Ctl);
    follower.sub(&[topic.as_str()]).unwrap().unwrap();
    eventually(LONG_WAIT, || {
        snap_of(&mut client, &topic)
            .as_array()
            .is_some_and(|rows| !rows.is_empty())
    });
    let rows = snap_of(&mut client, &topic);
    assert_eq!(titles(&rows), ["Early", "Standup"], "{rows}");
    assert_eq!(rows[0]["day"], tomorrow.to_string());
    assert_eq!(rows[0]["sub"], "07:00 – 07:30");

    write_cached(
        &cache,
        HOME_URL_AS_FETCHED,
        &[event(tomorrow, "1200", "1300", "Lunch")],
    );
    write_timer_due(&core, &tz, tomorrow.at(12, 30, 0, 0));
    eventually(LONG_WAIT, || {
        snap_of(&mut client, &topic).as_array().unwrap().len() == 4
    });
    let rows = snap_of(&mut client, &topic);
    assert_eq!(
        titles(&rows),
        ["Early", "Standup", "Lunch", "10 min timer"],
        "{rows}"
    );
    assert_eq!(rows[3]["kind"], "timer");

    assert_links_stay_in_core(&mut client, &topic);
    assert_acting_is_denied(&mut client);
    drop(core);
    fs::remove_dir_all(&config).ok();
    fs::remove_dir_all(&cache).ok();
}
