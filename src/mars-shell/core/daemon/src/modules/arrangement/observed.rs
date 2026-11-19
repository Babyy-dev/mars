use super::density;
use super::identity::Connected;
use super::layout::Layout;
use super::output::{Mode, Output};
use super::rules::Lid;
use super::screen::{Rotation, Screen, Use};

fn listed_rate(output: &Output, live: &Mode) -> f64 {
    output
        .rates_at(live.resolution)
        .into_iter()
        .find(|rate| {
            live.shown_as(&Mode {
                rate: *rate,
                ..*live
            })
        })
        .unwrap_or(live.rate)
}

fn overlaid(screen: &mut Screen, output: &Output, all: &[Output]) {
    let Some(live) = output.live(all) else {
        screen.use_as = Use::Off;
        return;
    };
    screen.use_as = match (screen.use_as, live.mirror_of.is_some()) {
        (_, true) => Use::Mirror,
        (Use::Main, false) => Use::Main,
        (Use::Extend | Use::Mirror | Use::Off, false) => Use::Extend,
    };
    if !screen.mode.shown_as(&live.mode) && live.mode.resolution.width > 0 {
        screen.mode = Mode {
            resolution: live.mode.resolution,
            rate: listed_rate(output, &live.mode),
        };
    }
    if !density::same_scale(screen.scale, live.scale) && live.scale > 0.0 {
        screen.scale = live.scale;
    }
    screen.rotation = Rotation::from_transform(live.transform);
    if live.mirror_of.is_none() {
        screen.at = live.at;
    }
}

#[must_use]
pub(super) fn observed(intended: &Layout, connected: &Connected, lid: Lid) -> Layout {
    let all: Vec<Output> = connected
        .screens
        .iter()
        .map(|(_, output)| output.clone())
        .collect();
    let mut layout = intended.clone();
    for (id, screen) in &mut layout.screens {
        let left_to_the_lid = lid == Lid::Shut && screen.internal();
        if let (Some(output), false) = (connected.output(id), left_to_the_lid) {
            overlaid(screen, output, &all);
        }
    }
    layout.with_one_main();
    layout.shift_origin();
    layout
}
