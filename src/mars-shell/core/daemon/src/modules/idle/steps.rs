use std::fmt::Write as _;
use std::time::Duration;

use serde_json::{Value, json};

use super::machine::Machine;
use crate::mailbox::CmdError;
use crate::modules::theme::settings_file::{
    Entry, IDLE_DIM, IDLE_LOCK, IDLE_SCREEN_OFF, IDLE_SLEEP, IdleSetting,
};

const LONGEST: Duration = Duration::from_hours(24);
const KEYBOARD_DIM_LAG: Duration = Duration::from_secs(3);
const FILE_HEAD: &str =
    "# Per machine, not in git. mars-core rewrites this from Settings > Lock & Sleep.\n";
const DIM_SCREEN: &str = "mars-idle-dim dim screen";
const DIM_KEYBOARD: &str = "mars-idle-dim dim keyboard";
const UNDIM: &str = "mars-idle-dim undim";
const LOCK_UNLESS_PLAYING: &str =
    "playerctl -a status 2>/dev/null | grep -q Playing || loginctl lock-session";
const SCREEN_OFF_UNLESS_PLAYING: &str = "playerctl -a status 2>/dev/null | grep -q Playing || \
                                         hyprctl dispatch 'hl.dsp.dpms({ action = \"off\" })'";
const SCREEN_BACK_ON: &str =
    "hyprctl dispatch 'hl.dsp.dpms({ action = \"on\" })' && mars-idle-dim undim";
const SLEEP_UNLESS_BUSY: &str = "mars-idle-sleep";
const SLEEP_NO_LONGER_DUE: &str = "rm -f \"$XDG_RUNTIME_DIR/mars-shell/sleep-due\"";

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Step {
    Dim,
    Lock,
    ScreenOff,
    Sleep,
}

impl Step {
    const IN_ORDER: [Step; 4] = [Step::Dim, Step::Lock, Step::ScreenOff, Step::Sleep];

    fn key(self) -> &'static str {
        match self {
            Step::Dim => IDLE_DIM,
            Step::Lock => IDLE_LOCK,
            Step::ScreenOff => IDLE_SCREEN_OFF,
            Step::Sleep => IDLE_SLEEP,
        }
    }

    fn default_after(self, machine: Machine) -> Option<Duration> {
        let seconds = match self {
            Step::Dim => 120,
            Step::Lock => 210,
            Step::ScreenOff => 250,
            Step::Sleep if machine == Machine::Virtual => return None,
            Step::Sleep => 300,
        };
        Some(Duration::from_secs(seconds))
    }

    fn saved(self, setting: &IdleSetting) -> Option<i64> {
        match self {
            Step::Dim => setting.dim,
            Step::Lock => setting.lock,
            Step::ScreenOff => setting.screen_off,
            Step::Sleep => setting.sleep,
        }
    }
}

struct Listener {
    after: Duration,
    on_timeout: &'static str,
    on_resume: Option<&'static str>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) struct Steps {
    after: [Option<Duration>; 4],
}

impl Steps {
    #[must_use]
    pub(super) fn in_effect(setting: &IdleSetting, machine: Machine) -> Steps {
        Steps {
            after: Step::IN_ORDER.map(|step| match step.saved(setting) {
                Some(0) => None,
                Some(seconds) => u64::try_from(seconds)
                    .ok()
                    .map(Duration::from_secs)
                    .filter(|after| *after <= LONGEST)
                    .or(step.default_after(machine)),
                None => step.default_after(machine),
            }),
        }
    }

    pub(super) fn asked(args: &Value) -> bool {
        Step::IN_ORDER
            .iter()
            .any(|step| args.get(step.key()).is_some())
    }

    pub(super) fn changed_by(self, args: &Value) -> Result<Steps, CmdError> {
        let mut changed = self;
        for (slot, step) in changed.after.iter_mut().zip(Step::IN_ORDER) {
            let Some(asked) = args.get(step.key()) else {
                continue;
            };
            *slot = after_asked(step, asked)?;
        }
        if !changed.in_order() {
            return Err(CmdError::bad_request(
                "each step comes no sooner than the one before it: dim, lock, screen_off, sleep"
                    .into(),
            ));
        }
        Ok(changed)
    }

    fn in_order(&self) -> bool {
        let set: Vec<Duration> = self.after.iter().flatten().copied().collect();
        set.windows(2).all(|pair| pair[0] <= pair[1])
    }

    #[must_use]
    pub(super) fn entries_changed_from(&self, before: Steps) -> Vec<(&'static str, Entry)> {
        Step::IN_ORDER
            .iter()
            .zip(self.after.iter().zip(before.after))
            .filter(|(_, (after, was))| **after != *was)
            .map(|(step, (after, _))| (step.key(), Entry::Integer(seconds(*after))))
            .collect()
    }

    #[must_use]
    pub(super) fn published(&self) -> Value {
        let mut published = json!({});
        for (step, after) in Step::IN_ORDER.iter().zip(self.after) {
            published[step.key()] = seconds(after).into();
        }
        published
    }

    fn listeners(&self) -> Vec<Listener> {
        let mut listeners = Vec::new();
        for (step, after) in Step::IN_ORDER.into_iter().zip(self.after) {
            let Some(after) = after else {
                continue;
            };
            match step {
                Step::Dim => {
                    listeners.push(Listener {
                        after,
                        on_timeout: DIM_SCREEN,
                        on_resume: Some(UNDIM),
                    });
                    listeners.push(Listener {
                        after: after + KEYBOARD_DIM_LAG,
                        on_timeout: DIM_KEYBOARD,
                        on_resume: Some(UNDIM),
                    });
                }
                Step::Lock => listeners.push(Listener {
                    after,
                    on_timeout: LOCK_UNLESS_PLAYING,
                    on_resume: None,
                }),
                Step::ScreenOff => listeners.push(Listener {
                    after,
                    on_timeout: SCREEN_OFF_UNLESS_PLAYING,
                    on_resume: Some(SCREEN_BACK_ON),
                }),
                Step::Sleep => listeners.push(Listener {
                    after,
                    on_timeout: SLEEP_UNLESS_BUSY,
                    on_resume: Some(SLEEP_NO_LONGER_DUE),
                }),
            }
        }
        listeners
    }

    #[must_use]
    pub(super) fn hypridle_text(&self) -> String {
        let mut text = String::from(FILE_HEAD);
        for listener in self.listeners() {
            write!(
                text,
                "\nlistener {{\n    timeout = {}\n    on-timeout = {}\n",
                listener.after.as_secs(),
                listener.on_timeout
            )
            .expect("writing to a String never fails");
            if let Some(on_resume) = listener.on_resume {
                writeln!(text, "    on-resume = {on_resume}")
                    .expect("writing to a String never fails");
            }
            text.push_str("}\n");
        }
        text
    }
}

fn after_asked(step: Step, asked: &Value) -> Result<Option<Duration>, CmdError> {
    let after = asked
        .as_u64()
        .map(Duration::from_secs)
        .filter(|after| *after <= LONGEST)
        .ok_or_else(|| {
            CmdError::bad_request(format!(
                "{}: whole seconds, 0 (never) to {}",
                step.key(),
                LONGEST.as_secs()
            ))
        })?;
    Ok((!after.is_zero()).then_some(after))
}

fn seconds(after: Option<Duration>) -> i64 {
    after.map_or(0, |after| {
        i64::try_from(after.as_secs()).expect("a step is at most a day long")
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    const TODAYS_FILE: &str = "# Per machine, not in git. mars-core rewrites this from Settings > Lock & Sleep.

listener {
    timeout = 120
    on-timeout = mars-idle-dim dim screen
    on-resume = mars-idle-dim undim
}

listener {
    timeout = 123
    on-timeout = mars-idle-dim dim keyboard
    on-resume = mars-idle-dim undim
}

listener {
    timeout = 210
    on-timeout = playerctl -a status 2>/dev/null | grep -q Playing || loginctl lock-session
}

listener {
    timeout = 250
    on-timeout = playerctl -a status 2>/dev/null | grep -q Playing || hyprctl dispatch 'hl.dsp.dpms({ action = \"off\" })'
    on-resume = hyprctl dispatch 'hl.dsp.dpms({ action = \"on\" })' && mars-idle-dim undim
}

listener {
    timeout = 300
    on-timeout = mars-idle-sleep
    on-resume = rm -f \"$XDG_RUNTIME_DIR/mars-shell/sleep-due\"
}
";

    #[test]
    fn nothing_saved_gives_todays_steps() {
        let steps = Steps::in_effect(&IdleSetting::default(), Machine::Physical);
        assert_eq!(
            steps.published(),
            json!({"dim": 120, "lock": 210, "screen_off": 250, "sleep": 300})
        );
        assert_eq!(steps.hypridle_text(), TODAYS_FILE);
    }

    #[test]
    fn a_step_set_to_never_has_no_listener() {
        let steps = Steps::in_effect(
            &IdleSetting {
                dim: Some(0),
                sleep: Some(0),
                ..IdleSetting::default()
            },
            Machine::Physical,
        );
        let text = steps.hypridle_text();
        assert!(!text.contains("mars-idle-dim dim"));
        assert!(!text.contains("mars-idle-sleep"));
        assert!(text.contains("timeout = 210"));
        assert_eq!(steps.published()["dim"], 0);
    }

    #[test]
    fn a_later_step_cannot_come_before_an_earlier_one() {
        let today = Steps::in_effect(&IdleSetting::default(), Machine::Physical);
        assert_eq!(
            today.changed_by(&json!({"lock": 60})).unwrap_err().code,
            "bad_request"
        );
        let raised = today
            .changed_by(&json!({"dim": 600, "lock": 600, "screen_off": 900, "sleep": 0}))
            .unwrap();
        assert_eq!(
            raised.published(),
            json!({"dim": 600, "lock": 600, "screen_off": 900, "sleep": 0})
        );
        let without_dim = today.changed_by(&json!({"dim": 0, "lock": 60})).unwrap();
        assert_eq!(without_dim.published()["lock"], 60);
    }

    #[test]
    fn only_the_steps_that_move_are_written() {
        let today = Steps::in_effect(&IdleSetting::default(), Machine::Physical);
        let keys = |args: Value| -> Vec<&'static str> {
            today
                .changed_by(&args)
                .unwrap()
                .entries_changed_from(today)
                .into_iter()
                .map(|(key, _)| key)
                .collect()
        };
        assert_eq!(
            keys(json!({"dim": 600, "lock": 600, "screen_off": 600, "sleep": 600})),
            ["dim", "lock", "screen_off", "sleep"]
        );
        assert_eq!(keys(json!({"dim": 120, "sleep": 0})), ["sleep"]);
        assert!(keys(json!({"lock": 210})).is_empty());
    }

    #[test]
    fn a_step_takes_whole_seconds_up_to_a_day() {
        let today = Steps::in_effect(&IdleSetting::default(), Machine::Physical);
        for wrong in [
            json!({"sleep": -1}),
            json!({"sleep": 1.5}),
            json!({"sleep": "5m"}),
            json!({"sleep": 86_401}),
        ] {
            assert_eq!(
                today.changed_by(&wrong).unwrap_err().code,
                "bad_request",
                "{wrong}"
            );
        }
    }

    #[test]
    fn a_saved_value_out_of_range_falls_back_to_its_default() {
        let steps = Steps::in_effect(
            &IdleSetting {
                lock: Some(-5),
                screen_off: Some(999_999),
                ..IdleSetting::default()
            },
            Machine::Physical,
        );
        assert_eq!(steps.published()["lock"], 210);
        assert_eq!(steps.published()["screen_off"], 250);
    }

    #[test]
    fn a_virtual_machine_never_sleeps_until_a_time_is_saved() {
        let unsaved = Steps::in_effect(&IdleSetting::default(), Machine::Virtual);
        assert_eq!(
            unsaved.published(),
            json!({"dim": 120, "lock": 210, "screen_off": 250, "sleep": 0})
        );
        assert!(!unsaved.hypridle_text().contains("mars-idle-sleep"));
        let saved = Steps::in_effect(
            &IdleSetting {
                sleep: Some(600),
                ..IdleSetting::default()
            },
            Machine::Virtual,
        );
        assert_eq!(saved.published()["sleep"], 600);
        assert!(saved.hypridle_text().contains("mars-idle-sleep"));
    }

    #[test]
    fn a_sleep_time_out_of_range_on_a_virtual_machine_is_never() {
        let steps = Steps::in_effect(
            &IdleSetting {
                sleep: Some(999_999),
                ..IdleSetting::default()
            },
            Machine::Virtual,
        );
        assert_eq!(steps.published()["sleep"], 0);
    }

    #[test]
    fn turning_sleep_on_in_a_virtual_machine_is_written() {
        let unsaved = Steps::in_effect(&IdleSetting::default(), Machine::Virtual);
        let entries = unsaved
            .changed_by(&json!({"sleep": 300}))
            .unwrap()
            .entries_changed_from(unsaved);
        assert_eq!(entries.len(), 1);
        assert_eq!(entries[0].0, "sleep");
    }
}
