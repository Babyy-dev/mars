use std::path::PathBuf;

use serde_json::{Map, Value};

use super::density;
use super::geometry::Point;
use super::identity::{Connected, ScreenId};
use super::layout::{Layout, LayoutError};
use super::output::{Mode, Output, Resolution};
use super::screen::{self, Colour, Depth, Rotation, Screen, Use, Workspaces};

const FARTHEST_PLACE: i32 = 100_000;
const SETTINGS: [&str; 9] = [
    "size",
    "resolution",
    "rate",
    "rotation",
    "smooth",
    "colour",
    "depth",
    "hdr",
    "workspaces",
];

#[derive(Clone, Debug, PartialEq)]
pub(super) enum What {
    Place(Point),
    Main,
    Use(Use),
    Size(usize),
    Resolution(Resolution),
    Rate(f64),
    Rotation(Rotation),
    Smooth(bool),
    Colour(Colour),
    Depth(Depth),
    Hdr(bool),
    Workspaces(Workspaces),
    Profile(Option<PathBuf>),
}

#[derive(Clone, Debug, PartialEq)]
pub(super) struct Change {
    pub id: ScreenId,
    pub what: What,
}

#[derive(Clone, Debug, PartialEq)]
pub(super) enum ChangeError {
    BadRequest(String),
    Layout(LayoutError),
}

impl From<LayoutError> for ChangeError {
    fn from(error: LayoutError) -> ChangeError {
        ChangeError::Layout(error)
    }
}

fn bad(text: &str) -> ChangeError {
    ChangeError::BadRequest(text.into())
}

impl Change {
    #[must_use]
    pub(super) fn risky(&self) -> bool {
        matches!(
            self.what,
            What::Use(Use::Mirror | Use::Off)
                | What::Resolution(_)
                | What::Rate(_)
                | What::Depth(_)
                | What::Hdr(_)
        )
    }

    pub(super) fn asked(verb: &str, args: &Value) -> Result<Change, ChangeError> {
        let id = args
            .get("id")
            .and_then(Value::as_str)
            .ok_or_else(|| bad("id: a thing's id"))?;
        let what = match verb {
            "arrangement.place" => What::Place(Point {
                x: whole_number(args, "x")?,
                y: whole_number(args, "y")?,
            }),
            "arrangement.main" => What::Main,
            "arrangement.use" => What::Use(
                args.get("use")
                    .and_then(Value::as_str)
                    .and_then(|name| screen::named(&Use::ALL, name, Use::as_str))
                    .ok_or_else(|| bad("use: main, extend, mirror or off"))?,
            ),
            "arrangement.set" => setting(args.as_object().ok_or_else(|| bad("args"))?)?,
            "arrangement.profile" => What::Profile(match args.get("path") {
                None | Some(Value::Null) => None,
                Some(Value::String(path)) => Some(profile_path(path)?),
                Some(_) => return Err(bad("path: an ICC file's absolute path, or none")),
            }),
            _ => return Err(bad("not a change")),
        };
        Ok(Change {
            id: ScreenId(id.into()),
            what,
        })
    }

    pub(super) fn applied(
        &self,
        layout: &Layout,
        connected: &Connected,
    ) -> Result<Layout, ChangeError> {
        let mut changed = layout.clone();
        let id = &self.id;
        let output = connected
            .output(id)
            .ok_or(ChangeError::Layout(LayoutError::UnknownThing))?;
        match &self.what {
            What::Place(at) => changed.place(id, *at)?,
            What::Main => changed.make_main(id)?,
            What::Use(use_as) => changed.set_use(id, *use_as)?,
            What::Workspaces(workspaces) => claim_workspaces(&mut changed, id, *workspaces),
            what => {
                let screen = changed.screen_mut(id)?;
                screen_changed(screen, output, what)?;
                let main = changed.main().map(|(main, _)| main.clone());
                changed.settle(main.as_ref());
            }
        }
        Ok(changed)
    }
}

fn whole_number(args: &Value, key: &str) -> Result<i32, ChangeError> {
    args.get(key)
        .and_then(Value::as_i64)
        .filter(|number| number.abs() <= i64::from(FARTHEST_PLACE))
        .and_then(|number| i32::try_from(number).ok())
        .ok_or_else(|| {
            ChangeError::BadRequest(format!(
                "{key}: a whole number within {FARTHEST_PLACE} of the origin"
            ))
        })
}

fn profile_path(path: &str) -> Result<PathBuf, ChangeError> {
    let path = PathBuf::from(path);
    let fits_in_a_rule = !path.as_os_str().is_empty()
        && path.is_absolute()
        && path
            .to_str()
            .is_some_and(|text| !text.chars().any(char::is_control));
    if fits_in_a_rule {
        Ok(path)
    } else {
        Err(bad("path: an ICC file's absolute path, or none"))
    }
}

fn setting(args: &Map<String, Value>) -> Result<What, ChangeError> {
    let asked: Vec<&str> = SETTINGS
        .into_iter()
        .filter(|key| args.contains_key(*key))
        .collect();
    let [key] = asked[..] else {
        return Err(ChangeError::BadRequest(format!(
            "one of {} besides id",
            SETTINGS.join(", ")
        )));
    };
    let value = &args[key];
    let flag = || {
        value
            .as_bool()
            .ok_or_else(|| ChangeError::BadRequest(format!("{key}: true or false")))
    };
    let text = || value.as_str().unwrap_or_default();
    match key {
        "size" => value
            .as_u64()
            .and_then(|index| usize::try_from(index).ok())
            .map(What::Size)
            .ok_or_else(|| bad("size: an index into sizes")),
        "resolution" => text()
            .parse()
            .map(What::Resolution)
            .map_err(|()| bad("resolution: a key from resolutions")),
        "rate" => value
            .as_f64()
            .map(What::Rate)
            .ok_or_else(|| bad("rate: one of rates")),
        "rotation" => value
            .as_u64()
            .and_then(|degrees| {
                Rotation::ALL
                    .into_iter()
                    .find(|rotation| u64::from(rotation.degrees()) == degrees)
            })
            .map(What::Rotation)
            .ok_or_else(|| bad("rotation: 0, 90, 180 or 270")),
        "smooth" => flag().map(What::Smooth),
        "colour" => screen::named(&Colour::ALL, text(), Colour::as_str)
            .map(What::Colour)
            .ok_or_else(|| bad("colour: vivid or true")),
        "depth" => value
            .as_u64()
            .and_then(|bits| {
                Depth::ALL
                    .into_iter()
                    .find(|depth| u64::from(depth.bits()) == bits)
            })
            .map(What::Depth)
            .ok_or_else(|| bad("depth: 8 or 10")),
        "hdr" => flag().map(What::Hdr),
        _ => screen::named(&Workspaces::ALL, text(), Workspaces::as_str)
            .map(What::Workspaces)
            .ok_or_else(|| bad("workspaces: any, 1-5 or 6-10")),
    }
}

fn claim_workspaces(layout: &mut Layout, id: &ScreenId, workspaces: Workspaces) {
    for (other, screen) in &mut layout.screens {
        if other == id {
            screen.workspaces = workspaces;
        } else if workspaces != Workspaces::Any && screen.workspaces == workspaces {
            screen.workspaces = Workspaces::Any;
        }
    }
}

fn screen_changed(screen: &mut Screen, output: &Output, what: &What) -> Result<(), ChangeError> {
    match what {
        What::Size(index) => {
            screen.scale = *screen
                .sizes(output)
                .scales
                .get(*index)
                .ok_or_else(|| bad("size: an index into sizes"))?;
        }
        What::Resolution(resolution) => resized(screen, output, *resolution)?,
        What::Rate(rate) => {
            let offered = output.rates_at(screen.mode.resolution);
            screen.mode.rate = offered
                .into_iter()
                .find(|offered| Mode::same_rate(*offered, *rate))
                .ok_or_else(|| bad("rate: one of rates"))?;
        }
        What::Rotation(rotation) => screen.rotation = *rotation,
        What::Smooth(on) => screen.smooth = *on,
        What::Colour(colour) => screen.colour = *colour,
        What::Depth(depth) => {
            screen.depth = *depth;
            screen.hdr &= *depth == Depth::Ten;
        }
        What::Hdr(on) => {
            if *on && !output.hdr_capable() {
                return Err(bad("hdr: this screen has no high dynamic range"));
            }
            screen.hdr = *on;
            if *on {
                screen.depth = Depth::Ten;
            }
        }
        What::Profile(path) => screen.profile.clone_from(path),
        What::Place(_) | What::Main | What::Use(_) | What::Workspaces(_) => {}
    }
    Ok(())
}

fn resized(
    screen: &mut Screen,
    output: &Output,
    resolution: Resolution,
) -> Result<(), ChangeError> {
    if !output.resolutions().contains(&resolution) {
        return Err(bad("resolution: a key from resolutions"));
    }
    let rates = output.rates_at(resolution);
    let rate = rates
        .iter()
        .copied()
        .find(|rate| Mode::same_rate(*rate, screen.mode.rate))
        .or_else(|| rates.first().copied())
        .ok_or_else(|| bad("resolution: a key from resolutions"))?;
    screen.mode = Mode { resolution, rate };
    let fits = density::whole_pixel_scales(resolution)
        .into_iter()
        .any(|scale| density::same_scale(scale, screen.scale));
    if !fits {
        let distance = screen::distance_of(output);
        screen.scale = density::best_scale(resolution, output.physical_width, distance);
    }
    Ok(())
}
