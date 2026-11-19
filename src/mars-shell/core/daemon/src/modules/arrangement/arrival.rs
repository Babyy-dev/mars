use super::identity::{Connected, ScreenId};
use super::layout::Layout;
use super::layout_file::{NewScreen, Remembered};
use super::output::Output;
use super::screen::{Screen, Use};

#[derive(Clone, Debug, Default, PartialEq)]
pub(super) struct Arrival {
    pub layout: Layout,
    pub to_ask_about: Vec<ScreenId>,
}

fn on_their_ports(layout: &mut Layout, connected: &Connected) {
    layout
        .screens
        .retain(|id, screen| match connected.output(id) {
            Some(output) => {
                screen.connector.clone_from(&output.name);
                true
            }
            None => false,
        });
}

#[must_use]
pub(super) fn arrival(remembered: &mut Remembered, connected: &Connected) -> Arrival {
    let set = connected.set_key();
    if let Some(known) = remembered.remembered(&set) {
        let mut layout = known.clone();
        on_their_ports(&mut layout, connected);
        if layout.screens.len() == connected.screens.len() {
            return Arrival {
                layout: normalised(layout, connected),
                to_ask_about: Vec::new(),
            };
        }
    }
    let mut layout = remembered.latest_layout().cloned().unwrap_or_default();
    on_their_ports(&mut layout, connected);
    let mut to_ask_about = Vec::new();
    for (id, output) in &connected.screens {
        if layout.screens.contains_key(id) {
            continue;
        }
        if let Some(waiting) = remembered.waiting.remove(&output.name) {
            layout.screens.insert(id.clone(), waiting);
            continue;
        }
        let choice = remembered.choices.new_screen;
        let (screen, asked) = newcomer(output, choice, layout.screens.is_empty());
        layout.insert_beside(id.clone(), screen);
        if asked {
            to_ask_about.push(id.clone());
        }
    }
    Arrival {
        layout: normalised(layout, connected),
        to_ask_about,
    }
}

fn normalised(mut layout: Layout, connected: &Connected) -> Layout {
    for (id, screen) in &mut layout.screens {
        if let Some(output) = connected.output(id) {
            screen.fit_to(output);
        }
    }
    layout.with_one_main();
    let main = layout.main().map(|(main, _)| main.clone());
    layout.settle(main.as_ref());
    layout
}

fn newcomer(output: &Output, choice: NewScreen, alone: bool) -> (Screen, bool) {
    if alone || output.internal() {
        return (Screen::first_seen(output, Use::Extend), false);
    }
    match choice {
        NewScreen::Extend => (Screen::first_seen(output, Use::Extend), false),
        NewScreen::Ask => (Screen::first_seen(output, Use::Extend), true),
        NewScreen::Mirror => (Screen::first_seen(output, Use::Mirror), false),
    }
}
