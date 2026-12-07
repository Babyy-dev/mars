use std::io;

use serde_json::{Value, json};

use super::helper::{Abandoned, Conversation, HelperPlace, HelperSaid};

const ANNOUNCE: &str = "mars-fingerprint";
const TRY_AGAIN: &str = "Try again";
const TRIES_RAN_OUT: &str = "Fingerprint didn't match. Enter your password.";
const TIMED_OUT: &str = "Enter your password to continue";

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum LastLine {
    Info,
    Error,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct Touch {
    misses: u32,
    last_line: LastLine,
}

impl Touch {
    fn why_it_ended(self) -> &'static str {
        match self.last_line {
            LastLine::Error => TRIES_RAN_OUT,
            LastLine::Info => TIMED_OUT,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Phase {
    Starting,
    Announced,
    Touching(Touch),
    Asking,
    Checking,
}

impl Phase {
    fn name(self) -> &'static str {
        match self {
            Phase::Starting | Phase::Announced => "starting",
            Phase::Touching(_) => "touching",
            Phase::Asking => "asking",
            Phase::Checking => "checking",
        }
    }

    fn after(self, said: HelperSaid) -> (Phase, Heard) {
        match (self, said) {
            (phase, HelperSaid::Gained) => (phase, Heard::Gained),
            (phase, HelperSaid::NotGained) => (phase, Heard::NotGained),
            (_, HelperSaid::Info(text)) if text.trim() == ANNOUNCE => {
                (Phase::Announced, Heard::Hidden)
            }
            (Phase::Announced, HelperSaid::Info(_)) => {
                let touching = Phase::Touching(Touch {
                    misses: 0,
                    last_line: LastLine::Info,
                });
                let row = json!({
                    "phase": touching.name(), "ask": null, "touch": {"misses": 0},
                    "info": null, "error": null,
                });
                (touching, Heard::Shows(row))
            }
            (Phase::Touching(touch), HelperSaid::Info(_)) => {
                let touch = Touch {
                    last_line: LastLine::Info,
                    ..touch
                };
                (Phase::Touching(touch), Heard::Hidden)
            }
            (Phase::Touching(touch), HelperSaid::Error(_)) => {
                let misses = touch.misses.saturating_add(1);
                let touch = Touch {
                    misses,
                    last_line: LastLine::Error,
                };
                let row = json!({"touch": {"misses": misses}, "error": TRY_AGAIN, "info": null});
                (Phase::Touching(touch), Heard::Missed(row))
            }
            (Phase::Touching(touch), HelperSaid::Asks { text, echo }) => {
                let mut row = asks(&text, echo);
                row["touch"] = Value::Null;
                row["info"] = json!(touch.why_it_ended());
                row["error"] = Value::Null;
                (Phase::Asking, Heard::Shows(row))
            }
            (_, HelperSaid::Asks { text, echo }) => {
                (Phase::Asking, Heard::Shows(asks(&text, echo)))
            }
            (phase, HelperSaid::Info(text)) => {
                let row = json!({"info": text.trim(), "error": null});
                (phase, Heard::Shows(row))
            }
            (phase, HelperSaid::Error(text)) => {
                let row = json!({"error": text.trim(), "info": null});
                (phase, Heard::Shows(row))
            }
        }
    }
}

fn asks(text: &str, echo: bool) -> Value {
    json!({"phase": Phase::Asking.name(), "ask": {"text": text, "echo": echo}})
}

#[derive(Debug, PartialEq)]
pub(super) enum Heard {
    Hidden,
    Shows(Value),
    Missed(Value),
    Gained,
    NotGained,
}

#[derive(Debug)]
pub(super) struct NotAsking;

pub(super) struct Talk {
    conversation: Conversation,
    phase: Phase,
}

impl Talk {
    pub(super) async fn open(place: &HelperPlace, user: &str, cookie: &str) -> io::Result<Talk> {
        let conversation = Conversation::open(place, user, cookie).await?;
        Ok(Talk {
            conversation,
            phase: Phase::Starting,
        })
    }

    #[must_use]
    pub(super) fn starting_row() -> Value {
        json!({"phase": Phase::Starting.name(), "ask": null, "touch": null})
    }

    #[must_use]
    pub(super) fn is_touching(&self) -> bool {
        matches!(self.phase, Phase::Touching(_))
    }

    #[must_use]
    pub(super) fn in_fingerprint_step(&self) -> bool {
        matches!(self.phase, Phase::Announced | Phase::Touching(_))
    }

    pub(super) async fn next_said(&mut self) -> HelperSaid {
        self.conversation.next_said().await
    }

    #[must_use]
    pub(super) fn abandon(self) -> Abandoned {
        self.conversation.abandon()
    }

    pub(super) fn heard(&mut self, said: HelperSaid) -> Heard {
        let (phase, heard) = self.phase.after(said);
        self.phase = phase;
        heard
    }

    pub(super) async fn answer(&mut self, text: &str) -> Result<Value, NotAsking> {
        if self.phase != Phase::Asking {
            return Err(NotAsking);
        }
        if let Err(error) = self.conversation.answer(text).await {
            log::warn!("polkit: the helper went before the answer: {error}");
        }
        self.phase = Phase::Checking;
        Ok(json!({"phase": self.phase.name(), "ask": null, "info": null, "error": null}))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn heard_all(lines: Vec<HelperSaid>) -> (Phase, Vec<Heard>) {
        let mut phase = Phase::Starting;
        let mut heard = Vec::new();
        for said in lines {
            let (next, shown) = phase.after(said);
            phase = next;
            heard.push(shown);
        }
        (phase, heard)
    }

    fn info(text: &str) -> HelperSaid {
        HelperSaid::Info(text.into())
    }

    fn error(text: &str) -> HelperSaid {
        HelperSaid::Error(text.into())
    }

    fn password() -> HelperSaid {
        HelperSaid::Asks {
            text: "Password: ".into(),
            echo: false,
        }
    }

    #[test]
    fn an_info_after_the_announce_starts_touching_and_neither_is_shown() {
        let (phase, heard) = heard_all(vec![info(ANNOUNCE), info("Place your finger")]);
        assert_eq!(phase.name(), "touching");
        assert_eq!(heard[0], Heard::Hidden);
        let Heard::Shows(row) = &heard[1] else {
            panic!("touching shows: {heard:?}")
        };
        assert_eq!(row["touch"], json!({"misses": 0}));
        assert_eq!(row["info"], Value::Null);
    }

    #[test]
    fn a_prompt_after_the_announce_is_a_plain_password_ask() {
        let (phase, heard) = heard_all(vec![info(ANNOUNCE), password()]);
        assert_eq!(phase, Phase::Asking);
        assert_eq!(heard[1], Heard::Shows(asks("Password: ", false)));
    }

    #[test]
    fn every_error_while_touching_is_a_miss_that_only_says_try_again() {
        let (phase, heard) = heard_all(vec![
            info(ANNOUNCE),
            info("Place your finger"),
            error("Failed to match fingerprint"),
            info("Place your finger"),
            error("Remove your finger, and try touching the sensor again"),
        ]);
        assert_eq!(heard[3], Heard::Hidden);
        let Heard::Missed(row) = &heard[4] else {
            panic!("a miss shows: {heard:?}")
        };
        assert_eq!(row["touch"], json!({"misses": 2}));
        assert_eq!(row["error"], TRY_AGAIN);
        assert!(matches!(phase, Phase::Touching(Touch { misses: 2, .. })));
    }

    #[test]
    fn the_last_line_before_the_prompt_says_why_touching_ended() {
        let after = |last: HelperSaid| {
            let (_, heard) = heard_all(vec![info(ANNOUNCE), info("Place"), last, password()]);
            let Some(Heard::Shows(row)) = heard.into_iter().next_back() else {
                panic!("the prompt shows")
            };
            row
        };
        let ran_out = after(error("Failed to match fingerprint"));
        assert_eq!(ran_out["info"], TRIES_RAN_OUT);
        assert_eq!(ran_out["phase"], "asking");
        assert_eq!(ran_out["touch"], Value::Null);
        assert_eq!(after(info("Verification timed out"))["info"], TIMED_OUT);
    }

    #[test]
    fn lines_outside_the_step_show_as_pam_sent_them() {
        let (phase, heard) = heard_all(vec![info(" Hello "), error("Account locked")]);
        assert_eq!(phase, Phase::Starting);
        assert_eq!(
            heard,
            [
                Heard::Shows(json!({"info": "Hello", "error": null})),
                Heard::Shows(json!({"error": "Account locked", "info": null})),
            ]
        );
    }
}
