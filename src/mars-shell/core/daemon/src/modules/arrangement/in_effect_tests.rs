use serde_json::{Value, json};

use super::change::What;
use super::identity::Connected;
use super::layout::Layout;
use super::monitors_lua::imported;
use super::observed::observed;
use super::output::outputs_in;
use super::rules::{Lid, Purpose, rules_for};
use super::screen::{Depth, Use, Workspaces};
use super::tests::{NOW, TODAYS_FILE, changed, dell, desk_layout, fixture, fixture_answer, panel};

const SHUT: Purpose = Purpose::Now(Lid::Shut);

fn hyprland_showing(layout: &Layout) -> Value {
    let mut answer = fixture_answer("desk.json");
    for shown in answer.as_array_mut().unwrap() {
        let screen = layout
            .screens
            .values()
            .find(|screen| screen.connector == shown["name"])
            .unwrap();
        shown["x"] = json!(screen.at.x);
        shown["y"] = json!(screen.at.y);
        shown["scale"] = json!(screen.scale + 0.000_000_02);
        shown["refreshRate"] = json!(screen.mode.rate + 0.001);
        shown["disabled"] = json!(screen.use_as == Use::Off);
        shown["currentFormat"] = json!(match screen.depth {
            Depth::Ten => "XRGB2101010",
            Depth::Eight => "XRGB8888",
        });
    }
    answer
}

#[test]
fn under_a_shut_lid_turning_off_the_only_lit_screen_shows_nothing() {
    let layout = changed(&desk_layout(), dell(), What::Use(Use::Off));
    assert!(rules_for(&layout, NOW).shows_a_picture());
    assert!(!rules_for(&layout, SHUT).shows_a_picture());
}

#[test]
fn a_mirror_of_the_shut_panel_is_not_mirroring() {
    let today = imported(TODAYS_FILE, &fixture("desk.json")).layout;
    assert!(rules_for(&today, NOW).mirroring());
    assert!(!rules_for(&today, SHUT).mirroring());
}

#[test]
fn nothing_is_sent_when_hyprland_already_shows_the_layout() {
    let layout = desk_layout();
    let rules = rules_for(&layout, NOW);
    let shown = outputs_in(&hyprland_showing(&layout));
    assert_eq!(rules.eval_code(&shown, &rules.workspaces), None);
    let moved = changed(&layout, dell(), What::Size(0));
    let code = rules_for(&moved, NOW)
        .eval_code(&shown, &rules.workspaces)
        .unwrap();
    assert!(code.contains(r#"output = "DP-1""#), "{code}");
    assert!(!code.contains(r#"output = "eDP-1""#), "{code}");
    assert!(code.contains("hl.workspace_rule"), "{code}");
}

#[test]
fn workspace_rules_alone_are_sent_when_they_change() {
    let layout = desk_layout();
    let shown = outputs_in(&hyprland_showing(&layout));
    let before = rules_for(&layout, NOW).workspaces;
    let claimed = changed(&layout, dell(), What::Workspaces(Workspaces::FirstFive));
    let code = rules_for(&claimed, NOW).eval_code(&shown, &before).unwrap();
    assert!(!code.contains("hl.monitor"), "{code}");
    assert!(
        code.contains(r#"workspace = "5", monitor = "DP-1""#),
        "{code}"
    );
}

#[test]
fn a_screen_with_a_profile_is_always_sent() {
    let layout = changed(
        &desk_layout(),
        panel(),
        What::Profile(Some("/x/panel.icc".into())),
    );
    let rules = rules_for(&layout, NOW);
    let code = rules
        .eval_code(&outputs_in(&hyprland_showing(&layout)), &rules.workspaces)
        .unwrap();
    assert!(code.contains(r#"icc = "/x/panel.icc""#), "{code}");
    assert!(!code.contains(r#"output = "DP-1""#), "{code}");
}

#[test]
fn a_mirror_reported_by_monitor_id_counts_as_shown() {
    let layout = changed(&desk_layout(), dell(), What::Use(Use::Mirror));
    let mut answer = hyprland_showing(&layout);
    answer.as_array_mut().unwrap()[1]["mirrorOf"] = json!("0");
    let rules = rules_for(&layout, NOW);
    assert_eq!(
        rules.eval_code(&outputs_in(&answer), &rules.workspaces),
        None
    );
}

#[test]
fn what_hyprland_shows_after_a_half_applied_batch_is_what_is_published() {
    let wanted = changed(&desk_layout(), dell(), What::Use(Use::Off));
    let answer = hyprland_showing(&desk_layout());
    let connected = Connected::of(outputs_in(&answer), &wanted);
    let shown = observed(&wanted, &connected, Lid::Open);
    assert_eq!(shown.screens[&dell()].use_as, Use::Extend);
    assert_eq!(shown, desk_layout());
}
