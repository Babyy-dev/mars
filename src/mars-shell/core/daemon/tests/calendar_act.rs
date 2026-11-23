#![expect(
    clippy::unwrap_used,
    reason = "a test stops at the first value it didn't expect, at the line that met it"
)]

pub mod common;

use std::fmt::Write;
use std::fs;
use std::os::unix::fs::PermissionsExt;
use std::path::Path;
use std::path::PathBuf;

use common::user_manager::FakeUserManager;
use common::{Core, LONG_WAIT, calls, eventually, logging_script};
use jiff::tz::TimeZone;
use mars_core_proto::FromCore;
use mars_core_proto::Role;
use mars_core_proto::client::Client;
use serde_json::Value;
use serde_json::json;
use sha2::Digest;

const WORK_URL: &str = "https://calendar.google.com/calendar/ical/secret-a/basic.ics";
const TEAM_LINK: &str = "webcal://example.org/secret-team.ics";
const TEAM_URL: &str = "https://example.org/secret-team.ics";
const MEETING: &str = "https://meet.google.com/abc-defg-hij";
const SERVED: &str = "BEGIN:VCALENDAR\nVERSION:2.0\nX-WR-CALNAME:Team\\, Mars \nEND:VCALENDAR\n";

fn scratch(name: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!("mars-core-calact-{}-{name}", std::process::id()));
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

fn fake_tools(bin: &Path) {
    let curl = format!(
        "for last; do :; done\ncase \"$last\" in\n*bad*) printf 'hello200';;\n*down*) echo 'curl: (6) no host' >&2; exit 6;;\n*) printf '%s200' '{SERVED}';;\nesac\n"
    );
    logging_script(bin, "curl", &curl);
    logging_script(bin, "xdg-open", "");
}

fn write_work_calendar(config: &Path, cache: &Path, day: jiff::civil::Date) {
    fs::create_dir_all(config.join("mars")).unwrap();
    fs::write(
        config.join("mars/calendars"),
        format!("{WORK_URL} purple Work\n"),
    )
    .unwrap();
    let day = day.strftime("%Y%m%d");
    let ics = format!(
        "BEGIN:VCALENDAR\r\nVERSION:2.0\r\nBEGIN:VEVENT\r\nUID:sync\r\nDTSTART:{day}T090000\r\n\
         DTEND:{day}T100000\r\nSUMMARY:Sync\r\nLOCATION:{MEETING}\r\nEND:VEVENT\r\nEND:VCALENDAR\r\n"
    );
    fs::create_dir_all(cache.join("mars/calendars")).unwrap();
    fs::write(cache.join("mars/calendars").join(cache_name(WORK_URL)), ics).unwrap();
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

fn refusal(client: &mut Client, verb: &str, args: Value) -> (String, String) {
    let error = client.call(verb, args).unwrap().unwrap_err();
    (error.code, error.msg)
}

fn adding_downloads_and_keeps_it(client: &mut Client, bin: &Path, config: &Path, cache: &Path) {
    client
        .call("calendar.add", json!({"url": format!(" {TEAM_LINK} ")}))
        .unwrap()
        .unwrap();
    assert!(
        calls(bin)
            .last()
            .unwrap()
            .ends_with(&format!(" {TEAM_URL}")),
        "{:?}",
        calls(bin)
    );
    assert_eq!(
        fs::read_to_string(config.join("mars/calendars")).unwrap(),
        format!(
            "# the calendar panel's calendars: link, color, name (its Calendars page writes this)\n\
             {WORK_URL} purple Work\n{TEAM_URL} accent Team, Mars\n"
        )
    );
    let kept = cache.join("mars/calendars").join(cache_name(TEAM_URL));
    assert_eq!(fs::read_to_string(&kept).unwrap(), SERVED);
    assert_eq!(
        fs::metadata(&kept).unwrap().permissions().mode() & 0o777,
        0o600
    );
    let failed = |reason: &str| ("failed".to_string(), reason.to_string());
    assert_eq!(
        refusal(client, "calendar.add", json!({"url": TEAM_URL})),
        failed("Already added")
    );
    assert_eq!(
        refusal(
            client,
            "calendar.add",
            json!({"url": "https://bad.example/x.ics"})
        ),
        failed("That link isn't a calendar")
    );
    assert_eq!(
        refusal(
            client,
            "calendar.add",
            json!({"url": "https://down.example/x.ics"})
        ),
        failed("Couldn't open that link")
    );
    assert_eq!(
        refusal(client, "calendar.add", json!({"url": "not a link"})).0,
        "bad_request"
    );
}

fn removing_forgets_it_and_its_cache(client: &mut Client, config: &Path, cache: &Path) {
    let id = cache_name(TEAM_URL).trim_end_matches(".ics").to_string();
    client
        .call("calendar.remove", json!({"id": id}))
        .unwrap()
        .unwrap();
    let left = fs::read_to_string(config.join("mars/calendars")).unwrap();
    assert!(!left.contains(TEAM_URL), "{left}");
    assert!(left.contains(WORK_URL), "{left}");
    assert!(
        !cache
            .join("mars/calendars")
            .join(cache_name(TEAM_URL))
            .exists()
    );
    assert_eq!(
        refusal(client, "calendar.remove", json!({"id": id})).0,
        "not_found"
    );
}

fn joining_opens_the_meeting_as_an_app(client: &mut Client, bin: &Path, topic: &str) {
    let mut row = Value::Null;
    eventually(LONG_WAIT, || {
        row = snap_of(client, topic)[0].clone();
        row["title"] == "Sync"
    });
    client
        .call(
            "calendar.join",
            json!({"id": row["id"], "link": "https://elsewhere.example"}),
        )
        .unwrap()
        .unwrap();
    let opened = format!("xdg-open {MEETING}");
    eventually(LONG_WAIT, || calls(bin).contains(&opened));
    assert_eq!(
        refusal(
            client,
            "calendar.join",
            json!({"id": "2020-01-01|0.0|Gone"})
        )
        .0,
        "not_found"
    );
}

#[test]
fn add_remove_and_join_act_as_the_panel_did() {
    let config = scratch("config");
    let cache = scratch("cache");
    let bin = scratch("bin");
    let tomorrow = jiff::Timestamp::now()
        .to_zoned(TimeZone::system())
        .date()
        .tomorrow()
        .unwrap();
    fake_tools(&bin);
    write_work_calendar(&config, &cache, tomorrow);
    let no_apps = config.join("no-apps");
    let user_manager = FakeUserManager::start();
    let core = Core::start_with(
        &["--modules", "calendar"],
        &[
            ("PATH", bin.to_str().unwrap()),
            ("XDG_CONFIG_HOME", config.to_str().unwrap()),
            ("XDG_CACHE_HOME", cache.to_str().unwrap()),
            ("XDG_DATA_HOME", no_apps.to_str().unwrap()),
            ("XDG_DATA_DIRS", no_apps.to_str().unwrap()),
            ("DBUS_SESSION_BUS_ADDRESS", user_manager.address()),
        ],
    );
    let mut ui = core.client(Role::Ui);
    let topic = format!("calendar.events/{tomorrow}/{tomorrow}");
    let mut follower = core.client(Role::Ctl);
    follower.sub(&[topic.as_str()]).unwrap().unwrap();

    adding_downloads_and_keeps_it(&mut ui, &bin, &config, &cache);
    removing_forgets_it_and_its_cache(&mut ui, &config, &cache);
    joining_opens_the_meeting_as_an_app(&mut ui, &bin, &topic);
    assert!(!core.log().contains("secret"), "{}", core.log());

    drop(core);
    for dir in [config, cache, bin] {
        fs::remove_dir_all(dir).ok();
    }
}

#[test]
fn refresh_rewrites_the_cache_and_keeps_it_when_a_download_fails() {
    let config = scratch("rconfig");
    let cache = scratch("rcache");
    let bin = scratch("rbin");
    let tomorrow = jiff::Timestamp::now()
        .to_zoned(TimeZone::system())
        .date()
        .tomorrow()
        .unwrap();
    fake_tools(&bin);
    write_work_calendar(&config, &cache, tomorrow);
    let down_url = "https://down.example/secret-down.ics";
    let down_file = cache.join("mars/calendars").join(cache_name(down_url));
    fs::write(&down_file, "BEGIN:VCALENDAR\nold\nEND:VCALENDAR\n").unwrap();
    let list = config.join("mars/calendars");
    let listed = fs::read_to_string(&list).unwrap();
    fs::write(&list, format!("{listed}{down_url} accent Down\n")).unwrap();
    let core = Core::start_with(
        &["--modules", "calendar"],
        &[
            ("PATH", bin.to_str().unwrap()),
            ("XDG_CONFIG_HOME", config.to_str().unwrap()),
            ("XDG_CACHE_HOME", cache.to_str().unwrap()),
        ],
    );
    let mut ui = core.client(Role::Ui);
    let topic = format!("calendar.events/{tomorrow}/{tomorrow}");
    let mut follower = core.client(Role::Ctl);
    follower.sub(&[topic.as_str()]).unwrap().unwrap();
    eventually(LONG_WAIT, || snap_of(&mut ui, &topic)[0]["title"] == "Sync");

    ui.call("calendar.refresh", json!({})).unwrap().unwrap();
    let work_file = cache.join("mars/calendars").join(cache_name(WORK_URL));
    assert_eq!(fs::read_to_string(&work_file).unwrap(), SERVED);
    assert_eq!(
        fs::metadata(&work_file).unwrap().permissions().mode() & 0o777,
        0o600
    );
    assert!(fs::read_to_string(&down_file).unwrap().contains("old"));
    eventually(LONG_WAIT, || {
        snap_of(&mut ui, &topic).as_array().unwrap().is_empty()
    });

    fs::write(&list, format!("{down_url} accent Down\n")).unwrap();
    assert_eq!(
        refusal(&mut ui, "calendar.refresh", json!({})),
        (
            "failed".to_string(),
            "Couldn't reach your calendars".to_string()
        )
    );
    assert!(fs::read_to_string(&down_file).unwrap().contains("old"));
    assert!(!core.log().contains("secret"), "{}", core.log());

    drop(core);
    for dir in [config, cache, bin] {
        fs::remove_dir_all(dir).ok();
    }
}
