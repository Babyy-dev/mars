#![expect(
    clippy::print_stdout,
    clippy::print_stderr,
    reason = "a command line tool: stdout and stderr are its interface"
)]

use std::env;
use std::io;
use std::io::Write;
use std::path::PathBuf;
use std::process::exit;

use mars_core_proto::client::Client;
use mars_core_proto::mirror::Mirror;
use mars_core_proto::{FromCore, Msg, Role, ToCore, paths};
use serde_json::{Map, Value};

const USAGE: &str = "usage: mars-core-ctl [--dev | --dir PATH] topics | snap TOPIC | sub [--values] TOPIC... | call VERB [k=v ...|JSON]";

const EXIT_REFUSED: i32 = 1;
const EXIT_BAD_USAGE: i32 = 2;
const EXIT_NO_CORE: i32 = 3;

#[derive(Clone, Copy, PartialEq, Eq)]
enum Output {
    Messages,
    Values,
}

fn main() {
    let (dir, args) = core_dir_and_rest(env::args().skip(1).collect());
    let Some((command, rest)) = args.split_first() else {
        usage()
    };
    let socket = dir.join(paths::SOCKET);
    let mut client = Client::connect(&socket, Role::Ctl).unwrap_or_else(|error| {
        eprintln!("mars-core-ctl: no core at {}: {error}", socket.display());
        exit(EXIT_NO_CORE)
    });
    match command.as_str() {
        "topics" => print_topics(&client),
        "snap" => {
            let [topic] = rest else { usage() };
            print_snapshot(&mut client, topic);
        }
        "sub" => {
            let output = if rest.first().is_some_and(|arg| arg == "--values") {
                Output::Values
            } else {
                Output::Messages
            };
            let skipped = usize::from(output == Output::Values);
            let topics: Vec<&str> = rest[skipped..].iter().map(String::as_str).collect();
            if topics.is_empty() {
                usage();
            }
            subscribe(&mut client, &topics);
            follow(&mut client, output);
        }
        "call" => {
            let Some((verb, pairs)) = rest.split_first() else {
                usage()
            };
            call(&mut client, verb, command_args(pairs));
        }
        _ => usage(),
    }
}

fn core_dir_and_rest(mut args: Vec<String>) -> (PathBuf, Vec<String>) {
    let mut dir = paths::live_dir();
    loop {
        match args.first().map(String::as_str) {
            Some("--dev") => {
                dir = paths::dev_dir();
                args.remove(0);
            }
            Some("--dir") if args.len() > 1 => {
                dir = PathBuf::from(args.remove(1));
                args.remove(0);
            }
            _ => return (dir, args),
        }
    }
}

fn print_topics(client: &Client) {
    for topic in &client.welcome.topics {
        let kind = serde_json::to_value(topic.kind).expect("a kind serializes as a string");
        println!("{}\t{}", topic.name, kind.as_str().unwrap_or_default());
    }
}

fn print_snapshot(client: &mut Client, topic: &str) {
    subscribe(client, &[topic]);
    let mut mirror = Mirror::new();
    loop {
        let msg = client
            .recv()
            .unwrap_or_else(|error| fail(&error.to_string()));
        match mirror.apply(&msg) {
            Ok(Some(whole)) if whole == topic => {
                println!("{}", to_json(mirror.get(topic).unwrap_or(&Value::Null)));
                return;
            }
            Ok(_) => {}
            Err(gap) => fail(&gap.why),
        }
    }
}

fn call(client: &mut Client, verb: &str, args: Value) {
    match client.call(verb, args) {
        Ok(Ok(data)) => println!("{}", to_json(&data)),
        Ok(Err(error)) => {
            eprintln!("mars-core-ctl: {verb}: {error}");
            exit(EXIT_REFUSED)
        }
        Err(error) => fail(&error.to_string()),
    }
}

fn subscribe(client: &mut Client, topics: &[&str]) {
    match client.sub(topics) {
        Ok(Ok(())) => {}
        Ok(Err(error)) => {
            eprintln!("mars-core-ctl: {error}");
            exit(EXIT_REFUSED)
        }
        Err(error) => fail(&error.to_string()),
    }
}

fn follow(client: &mut Client, output: Output) {
    let mut mirror = Mirror::new();
    let stdout = io::stdout();
    loop {
        let msg = client
            .recv()
            .unwrap_or_else(|error| fail(&error.to_string()));
        let line = match output {
            Output::Values => value_line(client, &mut mirror, &msg),
            Output::Messages => Some(to_json(&msg)),
        };
        if let Some(line) = line {
            let mut out = stdout.lock();
            if writeln!(out, "{line}").and_then(|()| out.flush()).is_err() {
                exit(0);
            }
        }
        if let FromCore::Bye { why, .. } = &msg {
            fail(&format!("core said bye: {why}"));
        }
    }
}

fn value_line(client: &mut Client, mirror: &mut Mirror, msg: &Msg) -> Option<String> {
    if matches!(
        msg,
        FromCore::Ev { .. } | FromCore::Bye { .. } | FromCore::Err { .. }
    ) {
        return Some(to_json(msg));
    }
    match mirror.apply(msg) {
        Ok(Some(topic)) => {
            let value = mirror.get(&topic).cloned().unwrap_or(Value::Null);
            Some(serde_json::json!({"topic": topic, "value": value}).to_string())
        }
        Ok(None) => None,
        Err(gap) => {
            if let Err(error) = client.send(&ToCore::Resync { topic: gap.topic }) {
                fail(&error.to_string());
            }
            None
        }
    }
}

fn command_args(pairs: &[String]) -> Value {
    if let [one] = pairs
        && let Ok(object @ Value::Object(_)) = serde_json::from_str::<Value>(one)
    {
        return object;
    }
    let mut args = Map::new();
    for pair in pairs {
        let Some((name, text)) = pair.split_once('=') else {
            eprintln!("mars-core-ctl: {pair:?} isn't k=v");
            exit(EXIT_BAD_USAGE)
        };
        let value = serde_json::from_str(text).unwrap_or_else(|_| Value::String(text.to_string()));
        args.insert(name.to_string(), value);
    }
    Value::Object(args)
}

fn to_json(value: &impl serde::Serialize) -> String {
    serde_json::to_string(value).expect("a JSON value or message always serializes")
}

fn usage() -> ! {
    eprintln!("{USAGE}");
    exit(EXIT_BAD_USAGE)
}

fn fail(msg: &str) -> ! {
    eprintln!("mars-core-ctl: {msg}");
    exit(EXIT_NO_CORE)
}
