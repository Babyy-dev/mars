use std::collections::BTreeMap;
use std::path::PathBuf;
use std::sync::LazyLock;

use regex::Regex;

use super::geometry::Point;
use super::identity::Connected;
use super::layout::Layout;
use super::output::Mode;
use super::rules::{Purpose, rules_for};
use super::screen::{Colour, Depth, Rotation, Screen, Use, Workspaces};

pub(super) const HEADER: &str = "-- Written by mars-core from Settings > Arrangement \
(~/.config/mars/arrangement.toml). Edits here are replaced.";

const DEFAULT_SCALE: f64 = 1.0;

static LUA_COMMENT: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"--[^\n]*").expect("a fixed pattern"));
static MONITOR_CALL: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"(?s)hl\.monitor\(\s*\{(.*?)\}\s*\)").expect("a fixed pattern"));
static FIELD: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r#"(\w+)\s*=\s*("([^"]*)"|[^,\n]+)"#).expect("a fixed pattern"));

type Fields = BTreeMap<String, String>;

#[must_use]
pub(super) fn text_of(layout: &Layout) -> String {
    rules_for(layout, Purpose::AtLogin).file_text(HEADER)
}

fn rules_in(text: &str) -> Vec<Fields> {
    let text = LUA_COMMENT.replace_all(text, "");
    MONITOR_CALL
        .captures_iter(&text)
        .map(|call| {
            FIELD
                .captures_iter(&call[1])
                .map(|field| {
                    let value = field
                        .get(3)
                        .map_or_else(|| field[2].trim(), |quoted| quoted.as_str());
                    (field[1].to_string(), value.to_string())
                })
                .collect::<Fields>()
        })
        .filter(|fields| fields.contains_key("output"))
        .collect()
}

#[derive(Clone, Debug, Default, PartialEq)]
pub(super) struct Imported {
    pub layout: Layout,
    pub waiting: BTreeMap<String, Screen>,
}

#[must_use]
pub(super) fn imported(text: &str, connected: &Connected) -> Imported {
    let rules = rules_in(text);
    let for_every_screen = rules.iter().find(|rule| rule["output"].is_empty());
    let rule_for = |connector: &str| {
        rules
            .iter()
            .find(|rule| rule["output"] == connector)
            .or(for_every_screen)
    };
    let mut layout = Layout::default();
    let mut unplaced = Vec::new();
    for (id, output) in &connected.screens {
        let mut screen = Screen::first_seen(output, Use::Extend);
        let rule = rule_for(&output.name);
        if let Some(rule) = rule {
            overlay(&mut screen, rule);
        }
        if rule
            .and_then(|rule| position(rule.get("position")?))
            .is_some()
        {
            layout.screens.insert(id.clone(), screen);
        } else {
            unplaced.push((id.clone(), screen));
        }
    }
    for (id, screen) in unplaced {
        layout.insert_beside(id, screen);
    }
    layout.with_one_main();
    let main_at = |layout: &Layout| layout.main().map(|(_, main)| main.at).unwrap_or_default();
    let main_in_file = main_at(&layout);
    let main = layout.main().map(|(main, _)| main.clone());
    layout.settle(main.as_ref());
    let main_now = main_at(&layout);
    let shift = Point {
        x: main_now.x - main_in_file.x,
        y: main_now.y - main_in_file.y,
    };
    let waiting = rules
        .iter()
        .filter(|rule| {
            !rule["output"].is_empty()
                && !connected
                    .screens
                    .iter()
                    .any(|(_, output)| output.name == rule["output"])
        })
        .filter_map(|rule| waiting_screen(rule, shift))
        .map(|screen| (screen.connector.clone(), screen))
        .collect();
    Imported { layout, waiting }
}

fn waiting_screen(rule: &Fields, shift: Point) -> Option<Screen> {
    let turned_off = rule.get("disabled").is_some_and(|flag| flag == "true");
    let mode: Mode = match rule.get("mode").and_then(|mode| mode.parse().ok()) {
        Some(mode) => mode,
        None if turned_off => Mode::default(),
        None => return None,
    };
    let connector = rule["output"].clone();
    let mut screen = Screen {
        connector,
        use_as: Use::Extend,
        at: Point::default(),
        scale: DEFAULT_SCALE,
        mode,
        rotation: Rotation::Upright,
        smooth: false,
        colour: Colour::Vivid,
        depth: Depth::Eight,
        hdr: false,
        profile: None,
        workspaces: Workspaces::Any,
    };
    overlay(&mut screen, rule);
    screen.at.x += shift.x;
    screen.at.y += shift.y;
    Some(screen)
}

fn position(text: &str) -> Option<Point> {
    let (x, y) = text.split_once('x')?;
    Some(Point {
        x: x.trim().parse().ok()?,
        y: y.trim().parse().ok()?,
    })
}

fn overlay(screen: &mut Screen, rule: &Fields) {
    let field = |key: &str| rule.get(key).map(String::as_str);
    let number = |key: &str| field(key).and_then(|text| text.parse::<f64>().ok());
    if field("disabled") == Some("true") {
        screen.use_as = Use::Off;
    } else if field("mirror").is_some_and(|target| !target.is_empty()) {
        screen.use_as = Use::Mirror;
    }
    if let Some(mode) = field("mode").and_then(|mode| mode.parse().ok()) {
        screen.mode = mode;
    }
    if let Some(at) = field("position").and_then(position) {
        screen.at = at;
    }
    if let Some(scale) = number("scale").filter(|scale| *scale > 0.0) {
        screen.scale = scale;
    }
    if let Some(transform) = field("transform").and_then(|text| text.parse::<u8>().ok()) {
        screen.rotation = Rotation::from_transform(transform);
    }
    screen.smooth = screen.internal() || number("vrr").is_some_and(|vrr| vrr != 0.0);
    match field("bitdepth") {
        Some("10") => screen.depth = Depth::Ten,
        Some("8") => screen.depth = Depth::Eight,
        _ => {}
    }
    match field("cm") {
        Some("hdr") => {
            screen.hdr = true;
            screen.depth = Depth::Ten;
        }
        Some("edid") => screen.colour = Colour::TrueToLife,
        _ => {}
    }
    if let Some(icc) = field("icc").filter(|icc| !icc.is_empty()) {
        screen.profile = Some(PathBuf::from(icc));
    }
}
