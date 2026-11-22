use serde_json::Value;
use serde_json::json;

use super::files::TRANSCRIPT_TAIL_BYTES;
use super::files::tail_of;
use super::session::Session;
use super::text::Elapsed;
use super::text::describe;
use super::text::first_line;
use super::text::last_step;
use super::text::state_text;

const GOLDENS: &str = include_str!("../../../../goldens/claude.jsonl");
const SHOWN_DIFFERENCES: usize = 15;

fn session(file: &Value, unseen: bool) -> Session {
    let mut session = Session::parse(file).expect("a golden's session has a pid");
    session.unseen = unseen;
    session
}

fn text(value: &Value) -> &str {
    value.as_str().unwrap()
}

fn count(value: &Value) -> usize {
    usize::try_from(value.as_u64().unwrap()).unwrap()
}

fn transcript(input: &Value) -> String {
    let mut lines: Vec<&str> = input["before"]
        .as_array()
        .into_iter()
        .flatten()
        .map(text)
        .collect();
    lines.extend(std::iter::repeat_n(
        text(&input["filler"]),
        count(&input["filler_lines"]),
    ));
    lines.extend(input["lines"].as_array().unwrap().iter().map(text));
    lines.iter().flat_map(|line| [*line, "\n"]).collect()
}

fn run(function: &str, input: &Value) -> Value {
    match function {
        "first_line" => first_line(text(&input[0]), count(&input[1])).into(),
        "describe" => describe(text(&input[0]), &input[1]).into(),
        "last_step" => last_step(text(input).as_bytes()).map_or(Value::Null, Value::from),
        "state_text" => {
            let session = session(&input["session"], input["unseen"].as_bool().unwrap());
            let elapsed = if input["timed"].as_bool().unwrap() {
                Elapsed::Shown
            } else {
                Elapsed::Hidden
            };
            state_text(
                &session,
                input["now"].as_f64().unwrap(),
                text(&input["doing"]),
                elapsed,
            )
            .into()
        }
        "tail" => {
            let transcript = transcript(input);
            let bytes = transcript.as_bytes();
            let tail = tail_of(&bytes[bytes.len().saturating_sub(TRANSCRIPT_TAIL_BYTES)..]);
            json!({"title": tail.title, "prompt": tail.prompt, "doing": tail.doing})
        }
        "order" => {
            let mut list: Vec<Session> = input
                .as_array()
                .unwrap()
                .iter()
                .map(|x| session(&x["d"], x["unseen"].as_bool().unwrap()))
                .collect();
            list.sort_by(Session::order);
            list.iter().map(|s| s.pid).collect::<Vec<_>>().into()
        }
        other => panic!("no golden function {other}"),
    }
}

fn coarse(text: &str) -> String {
    let mut masked = String::new();
    for c in text.chars() {
        if !c.is_ascii_digit() || !masked.ends_with('#') {
            masked.push(if c.is_ascii_digit() { '#' } else { c });
        }
    }
    masked.replace(" h # min", " h")
}

fn same_wording(got: &Value, python: &Value) -> bool {
    match (got.as_str(), python.as_str()) {
        (Some(got), Some(python)) => coarse(got) == coarse(python),
        _ => got == python,
    }
}

#[test]
fn the_python_goldens_hold() {
    let mut checked = 0;
    let mut wrong = Vec::new();
    for line in GOLDENS.lines() {
        let case: Value = serde_json::from_str(line).unwrap();
        let function = case["fn"].as_str().unwrap();
        if function == "ago" {
            continue;
        }
        let got = run(function, &case["in"]);
        if !same_wording(&got, &case["out"]) {
            wrong.push(format!(
                "{function}({}) = {got}, Python: {}",
                case["in"], case["out"]
            ));
        }
        checked += 1;
    }
    assert!(checked > 3000, "the goldens are there ({checked})");
    assert!(
        wrong.is_empty(),
        "{} of {checked} differ:\n{}",
        wrong.len(),
        wrong[..wrong.len().min(SHOWN_DIFFERENCES)].join("\n")
    );
}
