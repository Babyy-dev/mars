use std::fs;
use std::path::PathBuf;

use serde_json::{Value, json};

use super::pill::{self, Out, Pill};
use super::words;

const GOLDENS: &str = include_str!("../../../../goldens/dictate.jsonl");

enum Timer {
    Done,
    Message(String),
}

struct PendingTimer {
    due_seconds: f64,
    timer: Timer,
}

struct Run {
    pill: Pill,
    now_seconds: f64,
    timers: Vec<PendingTimer>,
}

impl Run {
    fn new(now_seconds: f64) -> Run {
        Run {
            pill: Pill::default(),
            now_seconds,
            timers: Vec::new(),
        }
    }

    fn start_timers(&mut self, outs: Vec<Out>) -> Option<f64> {
        let mut level = None;
        for out in outs {
            let (stays, timer) = match out {
                Out::DoneTimer => (pill::DONE_STAYS, Timer::Done),
                Out::MessageTimer(stays, key) => (stays, Timer::Message(key)),
                Out::Level(v) => {
                    level = Some(v);
                    continue;
                }
                Out::Log(_) => continue,
            };
            let due_seconds = self.now_seconds + stays.as_secs_f64();
            self.timers.push(PendingTimer { due_seconds, timer });
        }
        if !self.pill.shown() {
            self.timers.clear();
        }
        level
    }

    fn next_due_by(&self, end: f64) -> Option<usize> {
        (0..self.timers.len())
            .filter(|&i| self.timers[i].due_seconds <= end)
            .min_by(|&a, &b| {
                let (due_a, due_b) = (self.timers[a].due_seconds, self.timers[b].due_seconds);
                due_a.total_cmp(&due_b).then(a.cmp(&b))
            })
    }

    fn advance(&mut self, seconds: f64) {
        let end = self.now_seconds + seconds;
        while let Some(i) = self.next_due_by(end) {
            let PendingTimer { due_seconds, timer } = self.timers.remove(i);
            self.now_seconds = self.now_seconds.max(due_seconds);
            match timer {
                Timer::Done => self.pill.done_over(),
                Timer::Message(key) => self.pill.message_over(&key),
            }
            if !self.pill.shown() {
                self.timers.clear();
            }
        }
        self.now_seconds = end;
    }
}

struct TempDir(PathBuf);

impl Drop for TempDir {
    fn drop(&mut self) {
        fs::remove_dir_all(&self.0).ok();
    }
}

fn play_event(run: &mut Run, dir: &TempDir, event: &[Value]) -> Option<f64> {
    match event[0].as_str().unwrap() {
        "send" => {
            let words: Vec<String> = event[1..]
                .iter()
                .map(|w| w.as_str().unwrap().to_string())
                .collect();
            let outs = run.pill.command(&words, run.now_seconds);
            run.start_timers(outs)
        }
        "pointer" => {
            run.pill.set_pointed(event[1].as_bool().unwrap());
            run.start_timers(Vec::new())
        }
        "undo" => {
            if let Some(word) = run.pill.learned.clone() {
                assert!(run.pill.take_undo(&word.heard, &word.meant));
                let outs = match words::forget(&dir.0, &word.heard) {
                    Ok(_) => run.pill.forgotten(&word.meant),
                    Err(_) => run.pill.forget_failed(),
                };
                run.start_timers(outs);
            }
            None
        }
        "wait" => {
            run.advance(event[1].as_f64().unwrap());
            None
        }
        other => panic!("{other}"),
    }
}

#[test]
fn the_pill_against_its_python() {
    let dir =
        TempDir(std::env::temp_dir().join(format!("mars-core-dictate-{}", std::process::id())));
    fs::create_dir_all(&dir.0).unwrap();
    let mut run = Run::new(0.0);
    let mut n = 0;
    for line in GOLDENS.lines() {
        let c: Value = serde_json::from_str(line).unwrap();
        if c.get("run").is_some() {
            run = Run::new(c["now"].as_f64().unwrap());
            fs::write(dir.0.join("words.tsv"), c["words_tsv"].as_str().unwrap()).unwrap();
            continue;
        }
        let seq_before = run.pill.seq;
        let level = play_event(&mut run, &dir, c["event"].as_array().unwrap());
        assert!(
            (run.now_seconds - c["now"].as_f64().unwrap()).abs() < 1e-9,
            "{c}"
        );
        let v = run.pill.json();
        let said = run.pill.seq > seq_before;
        let got = json!({
            "mode": v["mode"],
            "live": v["live"],
            "message": v["message"].as_object().map(|m| json!({"icon": m["icon"], "text": m["text"], "role": m["role"], "chip": m["chip"]})),
            "undo": v["learned"].is_object() && v["mode"] == "message",
            "armed": v["armed"],
            "level": level,
            "count": run.pill.seq,
            "shook": said && v["message"]["shake"] == true,
        });
        let mut want = c.clone();
        for k in ["event", "now", "words_tsv"] {
            want.as_object_mut().unwrap().remove(k);
        }
        assert_eq!(got, want, "{c}");
        if let Some(tsv) = c.get("words_tsv") {
            assert_eq!(
                fs::read_to_string(dir.0.join("words.tsv")).unwrap(),
                tsv.as_str().unwrap(),
                "{c}"
            );
        }
        n += 1;
    }
    assert!(n > 2000, "{n}");
}
