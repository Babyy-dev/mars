use std::env;

use jiff::tz::TimeZone;
use serde_json::Value;
use serde_json::json;

use super::calc;
use super::extras;
use super::query;
use super::row::Row;
use super::shortcuts;
use super::text;
use super::timer_units;
use super::timer_units::Wanted;
use super::timers;

const GOLDENS: &str = include_str!("../../../../goldens/launcher_act.jsonl");
const DROPPED_FROM_ARM: &str = "--setenv=PYTHONPATH=";
const DEFAULT_SHELL: &str = "/bin/sh";

struct World {
    binds: Value,
    now: f64,
    tz: TimeZone,
    golden_shell: String,
    shell: String,
}

fn words_of(typed: &str) -> Vec<String> {
    text::split(&text::lower(typed))
        .into_iter()
        .map(String::from)
        .collect()
}

fn acts(rows: &[Row]) -> Value {
    let act = |act: Option<&super::act::Act>| act.map_or(Value::Null, super::act::Act::wire);
    rows.iter()
        .map(|row| json!({"key": row.key, "act": act(row.act.as_ref()), "alt": act(row.alt_act.as_ref())}))
        .collect()
}

fn pending(entry: &Value) -> timers::Pending {
    timers::pending_of(entry).unwrap()
}

fn same_number(got: &Value, want: &Value) -> bool {
    (got.as_f64().unwrap() - want.as_f64().unwrap()).abs() < 1e-6
}

impl World {
    fn holds(&self, function: &str, input: &Value, want: &Value) -> bool {
        match function {
            "extras" => {
                let typed = input[0].as_str().unwrap();
                let others = usize::try_from(input[1].as_u64().unwrap()).unwrap();
                let rows = extras::rows(typed, &words_of(typed), others);
                let want: Value = serde_json::from_str(
                    &want.to_string().replace(&self.golden_shell, &self.shell),
                )
                .unwrap();
                acts(&rows) == want
            }
            "calc" => {
                let typed = input.as_str().unwrap();
                let rows: Vec<Row> = calc::answer(typed)
                    .map(|answer| query::calc_row(&answer, typed))
                    .into_iter()
                    .collect();
                acts(&rows) == *want
            }
            "shortcuts" => {
                let loaded = shortcuts::load(&self.binds);
                let typed = input.as_str().unwrap();
                acts(&shortcuts::rows(&loaded, &words_of(typed))) == *want
            }
            "timer_new" => {
                let typed = input.as_str().unwrap();
                let rows = timers::rows(typed, calc::phrasing(typed), &[], self.now, &self.tz);
                acts(&rows) == *want
            }
            "arm" => {
                let argv = timer_units::arm_argv(
                    &pending(&input[0]),
                    input[1].as_f64().unwrap(),
                    &self.tz,
                    &[],
                );
                let want: Vec<&str> = want
                    .as_array()
                    .unwrap()
                    .iter()
                    .map(|word| word.as_str().unwrap())
                    .filter(|word| !word.starts_with(DROPPED_FROM_ARM))
                    .collect();
                argv == want
            }
            "ring" => {
                let ringing =
                    timer_units::ringing(&pending(&input[0]), input[1].as_f64().unwrap(), &self.tz);
                json!([ringing.kind, ringing.name, ringing.body]) == *want
            }
            "add" => added_holds(input, want),
            other => panic!("no golden function {other}"),
        }
    }
}

fn added_holds(input: &Value, want: &Value) -> bool {
    let asked = &input[0];
    let wanted = Wanted {
        kind: asked["kind"].as_str().unwrap(),
        label: asked["label"].as_str().unwrap(),
        length: asked["length"].as_f64().unwrap(),
        due: asked["due"].as_f64().unwrap(),
    };
    let entry = timer_units::new_entry(&wanted, input[1].as_f64().unwrap());
    ["id", "kind", "label"]
        .iter()
        .all(|field| entry[field] == want[field])
        && ["due", "length", "set"]
            .iter()
            .all(|field| same_number(&entry[field], &want[field]))
}

#[test]
fn the_launcher_activation_goldens_hold() {
    let lines: Vec<Value> = GOLDENS
        .lines()
        .map(|line| serde_json::from_str(line).unwrap())
        .collect();
    let (first, cases) = lines.split_first().unwrap();
    let world = &first["in"];
    let world = World {
        binds: world["binds"].clone(),
        now: world["now"].as_f64().unwrap(),
        tz: TimeZone::get("Europe/Berlin").unwrap(),
        golden_shell: world["shell"].as_str().unwrap().to_string(),
        shell: env::var("SHELL").unwrap_or_else(|_| DEFAULT_SHELL.to_string()),
    };
    let failed: Vec<String> = cases
        .iter()
        .filter(|case| !world.holds(case["fn"].as_str().unwrap(), &case["in"], &case["out"]))
        .map(|case| format!("{} {}", case["fn"], case["in"]))
        .collect();
    assert!(
        failed.is_empty(),
        "{} of {} failed: {failed:#?}",
        failed.len(),
        cases.len()
    );
}
