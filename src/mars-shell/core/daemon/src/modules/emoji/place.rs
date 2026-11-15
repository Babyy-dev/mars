use serde_json::Value;
use serde_json::json;

use super::data::int_toward_zero;
use crate::modules::hypr::socket::query;

const EDGE: i64 = 10;
const GAP: f64 = 8.0;
const FIRST_COLUMN_INSET: f64 = 24.0;
const LARGEST_EXACT_WHOLE: f64 = 1e15;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum OpenedBy {
    Typing,
    Click,
}

#[derive(Clone, Copy, Debug)]
pub(super) struct PickerSize {
    pub width: i64,
    pub height: i64,
}

struct Answers<'answer> {
    pub monitors: &'answer Value,
    pub caret: &'answer Value,
    pub window: &'answer Value,
    pub pointer: &'answer Value,
}

#[derive(Debug, Clone, PartialEq)]
pub(super) struct Origin {
    pub x: f64,
    pub y: f64,
}

#[derive(Debug, Clone, PartialEq)]
pub(super) struct Place {
    pub monitor: Option<String>,
    pub x: i64,
    pub y: i64,
    pub origin: Origin,
}

fn whole_as_integer(number: f64) -> Value {
    if number.fract() == 0.0 && number.abs() < LARGEST_EXACT_WHOLE {
        json!(int_toward_zero(number))
    } else {
        json!(number)
    }
}

impl Place {
    #[must_use]
    pub(super) fn json(&self) -> Value {
        let origin = [
            whole_as_integer(self.origin.x),
            whole_as_integer(self.origin.y),
        ];
        json!({"monitor": self.monitor, "x": self.x, "y": self.y, "origin": origin})
    }
}

fn python_truthy(value: &Value) -> bool {
    match value {
        Value::Null => false,
        Value::Bool(flag) => *flag,
        Value::Number(number) => number.as_f64().is_some_and(|float| float != 0.0),
        Value::String(text) => !text.is_empty(),
        Value::Array(items) => !items.is_empty(),
        Value::Object(fields) => !fields.is_empty(),
    }
}

fn number_or_zero(value: &Value) -> f64 {
    value.as_f64().unwrap_or(0.0)
}

#[must_use]
fn caret_known(caret: &Value) -> bool {
    python_truthy(&caret["active"]) && caret.get("x").is_some()
}

struct Rect {
    x: f64,
    y: f64,
    width: f64,
    height: f64,
}

impl Rect {
    fn contains(&self, x: f64, y: f64) -> bool {
        self.x <= x && x < self.x + self.width && self.y <= y && y < self.y + self.height
    }
}

fn monitor_rect(monitor: &Value) -> Rect {
    let scale = monitor["scale"].as_f64().unwrap_or(1.0);
    let width = number_or_zero(&monitor["width"]) / scale;
    let height = number_or_zero(&monitor["height"]) / scale;
    let transform = monitor
        .get("transform")
        .and_then(Value::as_i64)
        .unwrap_or(0);
    let turned = transform.rem_euclid(2) == 1;
    Rect {
        x: number_or_zero(&monitor["x"]),
        y: number_or_zero(&monitor["y"]),
        width: if turned { height } else { width },
        height: if turned { width } else { height },
    }
}

struct Anchor {
    x: f64,
    top: f64,
    bottom: f64,
}

fn caret_anchor(caret: &Value) -> Anchor {
    let top = number_or_zero(&caret["y"]);
    Anchor {
        x: number_or_zero(&caret["x"]),
        top,
        bottom: top + number_or_zero(&caret["h"]).max(1.0),
    }
}

fn window_centre_anchor(window: &Value, size: PickerSize) -> Anchor {
    let at = |index: usize| number_or_zero(&window["at"][index]);
    let extent = |index: usize| number_or_zero(&window["size"][index]);
    let half = |length: f64| (length / 2.0).floor();
    let top = at(1) + half(extent(1)) - half(size.height as f64) - GAP;
    Anchor {
        x: at(0) + half(extent(0)) - half(size.width as f64) + FIRST_COLUMN_INSET,
        top,
        bottom: top,
    }
}

fn pointer_anchor(
    window: &Value,
    pointer: &Value,
    size: PickerSize,
    by: OpenedBy,
) -> Option<Anchor> {
    let pointer = match (pointer["x"].as_f64(), pointer["y"].as_f64()) {
        (Some(x), Some(y)) => Some(Anchor {
            x,
            top: y,
            bottom: y,
        }),
        _ => None,
    };
    if !python_truthy(&window["at"]) || (by == OpenedBy::Click && pointer.is_some()) {
        return pointer;
    }
    let window_rect = Rect {
        x: number_or_zero(&window["at"][0]),
        y: number_or_zero(&window["at"][1]),
        width: number_or_zero(&window["size"][0]),
        height: number_or_zero(&window["size"][1]),
    };
    match pointer {
        Some(pointer) if window_rect.contains(pointer.x, pointer.top) => Some(pointer),
        _ => Some(window_centre_anchor(window, size)),
    }
}

fn corner_place(size: PickerSize) -> Place {
    Place {
        monitor: None,
        x: EDGE,
        y: EDGE,
        origin: Origin {
            x: size.width as f64 / 2.0,
            y: 0.0,
        },
    }
}

fn clamped_to_screen(position: f64, room: f64) -> i64 {
    let far = int_toward_zero(room - EDGE as f64);
    EDGE.max(int_toward_zero(position).min(far))
}

#[must_use]
fn placement(size: PickerSize, by: OpenedBy, answers: &Answers) -> Place {
    let anchor = if by == OpenedBy::Typing && caret_known(answers.caret) {
        Some(caret_anchor(answers.caret))
    } else {
        pointer_anchor(answers.window, answers.pointer, size, by)
    };
    let Some(anchor) = anchor else {
        return corner_place(size);
    };
    let monitors = answers.monitors.as_array().map_or(&[][..], Vec::as_slice);
    let Some(monitor) = monitors
        .iter()
        .find(|monitor| monitor_rect(monitor).contains(anchor.x, anchor.top))
        .or_else(|| {
            monitors
                .iter()
                .find(|monitor| python_truthy(&monitor["focused"]))
        })
        .or(monitors.first())
    else {
        return corner_place(size);
    };
    let screen = monitor_rect(monitor);
    let (width, height) = (size.width as f64, size.height as f64);
    let (top, bottom, anchor_x) = (
        anchor.top - screen.y,
        anchor.bottom - screen.y,
        anchor.x - screen.x,
    );
    let below = bottom + GAP;
    let wanted_y = if below + height <= screen.height - EDGE as f64 {
        below
    } else {
        top - GAP - height
    };
    let x = clamped_to_screen(anchor_x - FIRST_COLUMN_INSET, screen.width - width);
    let y = clamped_to_screen(wanted_y, screen.height - height);
    Place {
        monitor: monitor["name"].as_str().map(String::from),
        x,
        y,
        origin: Origin {
            x: (anchor_x - x as f64).min(width).max(0.0),
            y: if y as f64 >= bottom { 0.0 } else { height },
        },
    }
}

async fn answer_or_null(what: &str) -> Value {
    query(what).await.unwrap_or(Value::Null)
}

pub(super) async fn ask(size: PickerSize, by: OpenedBy) -> Place {
    let caret = async {
        match by {
            OpenedBy::Typing => answer_or_null("marscaret").await,
            OpenedBy::Click => Value::Null,
        }
    };
    let (monitors, caret, window) = tokio::join!(
        answer_or_null("monitors"),
        caret,
        answer_or_null("activewindow")
    );
    let pointer = if caret_known(&caret) {
        Value::Null
    } else {
        answer_or_null("cursorpos").await
    };
    let answers = Answers {
        monitors: &monitors,
        caret: &caret,
        window: &window,
        pointer: &pointer,
    };
    placement(size, by, &answers)
}

#[cfg(test)]
mod goldens {
    use super::*;

    const GOLDENS: &str = include_str!("../../../../goldens/emoji_place.jsonl");

    fn questions_asked(by: OpenedBy, caret: &Value) -> Vec<&'static str> {
        let mut asked = vec!["monitors"];
        if by == OpenedBy::Typing {
            asked.push("marscaret");
        }
        asked.push("activewindow");
        if !(by == OpenedBy::Typing && caret_known(caret)) {
            asked.push("cursorpos");
        }
        asked
    }

    #[test]
    fn placement_against_its_python() {
        let mut checked = 0;
        for line in GOLDENS.lines() {
            let case: Value = serde_json::from_str(line).unwrap();
            if case["case"] != "place" {
                continue;
            }
            let from_hyprland = &case["answers"];
            let by = if case["typed"].as_bool().unwrap() {
                OpenedBy::Typing
            } else {
                OpenedBy::Click
            };
            let size = PickerSize {
                width: case["width"].as_i64().unwrap(),
                height: case["height"].as_i64().unwrap(),
            };
            let answers = Answers {
                monitors: &from_hyprland["monitors"],
                caret: &from_hyprland["marscaret"],
                window: &from_hyprland["activewindow"],
                pointer: &from_hyprland["cursorpos"],
            };
            let place = placement(size, by, &answers);
            let want = &case["out"];
            assert_eq!(
                json!([place.monitor, place.x, place.y]),
                json!([want[0], want[1], want[2]]),
                "{case}"
            );
            assert_eq!(
                (place.origin.x, place.origin.y),
                (want[3][0].as_f64().unwrap(), want[3][1].as_f64().unwrap()),
                "{case}"
            );
            let asked = questions_asked(by, &from_hyprland["marscaret"]);
            assert_eq!(json!(asked), case["asked"], "{case}");
            checked += 1;
        }
        assert_eq!(checked, 3000);
    }
}
