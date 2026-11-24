use std::collections::BTreeMap;
use std::path::Path;

use serde_json::{Value, json};

use crate::util::now_ms;

pub(in crate::modules) type Row = (u64, String, bool, String, u64, u64, String);

const SERVICE_STOPPED: &str = "mars-link stopped";
const NO_PROGRESS: f64 = -1.0;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Stage {
    Sending,
    Receiving,
    Done,
    Canceled,
    Refused,
    Failed,
}

impl Stage {
    fn of(word: &str) -> Stage {
        match word {
            "sending" => Stage::Sending,
            "receiving" => Stage::Receiving,
            "done" => Stage::Done,
            "canceled" => Stage::Canceled,
            "refused" => Stage::Refused,
            _ => Stage::Failed,
        }
    }

    fn word(self) -> &'static str {
        match self {
            Stage::Sending => "sending",
            Stage::Receiving => "receiving",
            Stage::Done => "done",
            Stage::Canceled => "canceled",
            Stage::Refused => "refused",
            Stage::Failed => "failed",
        }
    }

    fn is_running(self) -> bool {
        matches!(self, Stage::Sending | Stage::Receiving)
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
struct Transfer {
    id: u64,
    key: String,
    sending: bool,
    stage: Stage,
    done: u64,
    total: u64,
    detail: String,
    name: String,
    ended_at: Option<i64>,
}

impl Transfer {
    fn from_row((id, key, sending, state, done, total, detail): Row) -> Transfer {
        Transfer {
            id,
            key,
            sending,
            stage: Stage::of(&state),
            done,
            total,
            detail,
            name: String::new(),
            ended_at: None,
        }
    }

    fn ended_at(&self, before: Option<i64>) -> Option<i64> {
        before.or_else(|| (!self.stage.is_running()).then(now_ms))
    }

    fn saved_file(&self) -> Option<&Path> {
        (!self.sending && self.stage == Stage::Done && !self.detail.is_empty())
            .then(|| Path::new(&self.detail))
    }

    fn shown_name(&self) -> String {
        if !self.name.is_empty() {
            return self.name.clone();
        }
        self.saved_file()
            .and_then(Path::file_name)
            .map(|name| name.to_string_lossy().into_owned())
            .unwrap_or_default()
    }

    fn shows_size(&self) -> bool {
        self.total > 0
            && match self.stage {
                Stage::Refused => false,
                Stage::Failed => self.detail.is_empty(),
                _ => true,
            }
    }

    fn line(&self, device: &str) -> String {
        let toward = if self.sending {
            format!("To {device}")
        } else {
            format!("From {device}")
        };
        match self.stage {
            Stage::Sending | Stage::Receiving => toward,
            Stage::Done => String::new(),
            Stage::Canceled => "Cancelled".to_string(),
            Stage::Refused => format!("{device} said no"),
            Stage::Failed if self.detail.is_empty() => "Failed".to_string(),
            Stage::Failed => format!("Failed · {}", self.detail),
        }
    }

    fn json(&self, device: &str) -> Value {
        json!({
            "id": self.id,
            "key": self.key,
            "device": device,
            "sending": self.sending,
            "state": self.stage.word(),
            "done": self.done,
            "total": self.total,
            "name": self.shown_name(),
            "detail": self.line(device),
            "sized": self.shows_size(),
            "path": self.saved_file(),
            "ended": self.ended_at,
        })
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum Arrival {
    New,
    Known,
}

#[derive(Debug, Default)]
pub(super) struct Transfers {
    newest_first: Vec<Transfer>,
    names_before_rows: BTreeMap<u64, String>,
    finished: u64,
}

impl Transfers {
    pub(super) fn merge(&mut self, row: Row) -> Arrival {
        let mut came = Transfer::from_row(row);
        let Some(held) = self.newest_first.iter_mut().find(|held| held.id == came.id) else {
            came.name = self.names_before_rows.remove(&came.id).unwrap_or_default();
            came.ended_at = came.ended_at(None);
            if came.stage == Stage::Done {
                self.finished += 1;
            }
            self.newest_first.insert(0, came);
            return Arrival::New;
        };
        if came.stage == Stage::Done && held.stage != Stage::Done {
            self.finished += 1;
        }
        came.name = std::mem::take(&mut held.name);
        came.ended_at = came.ended_at(held.ended_at);
        *held = came;
        Arrival::Known
    }

    pub(super) fn running_now(&mut self, rows: Vec<Row>) -> Vec<String> {
        for held in &mut self.newest_first {
            if held.stage.is_running() && !rows.iter().any(|row| row.0 == held.id) {
                held.stage = Stage::Failed;
                held.detail = SERVICE_STOPPED.to_string();
                held.ended_at = Some(now_ms());
            }
        }
        rows.into_iter()
            .filter_map(|row| {
                let key = row.1.clone();
                (self.merge(row) == Arrival::New).then_some(key)
            })
            .collect()
    }

    pub(super) fn name(&mut self, id: u64, name: String) {
        match self.newest_first.iter_mut().find(|held| held.id == id) {
            Some(held) => held.name = name,
            None => {
                self.names_before_rows.insert(id, name);
            }
        }
    }

    pub(super) fn clear_finished(&mut self) {
        self.newest_first.retain(|held| held.stage.is_running());
    }

    #[must_use]
    pub(super) fn is_running(&self, id: u64) -> bool {
        self.newest_first
            .iter()
            .any(|held| held.id == id && held.stage.is_running())
    }

    #[must_use]
    pub(super) fn saved_file(&self, id: u64) -> Option<&Path> {
        self.newest_first
            .iter()
            .find(|held| held.id == id)
            .and_then(Transfer::saved_file)
    }

    #[must_use]
    pub(super) fn finished(&self) -> u64 {
        self.finished
    }

    #[must_use]
    #[expect(
        clippy::cast_precision_loss,
        reason = "a fraction for a progress ring: bytes past 2^52 lose nothing visible"
    )]
    pub(super) fn progress(&self) -> f64 {
        let (done, total) = self
            .newest_first
            .iter()
            .filter(|held| held.stage.is_running() && held.total > 0)
            .fold((0_u64, 0_u64), |(done, total), held| {
                (done + held.done.min(held.total), total + held.total)
            });
        if total == 0 {
            return NO_PROGRESS;
        }
        done as f64 / total as f64
    }

    #[must_use]
    pub(super) fn json(&self, device_name: &dyn Fn(&str) -> String) -> Vec<Value> {
        self.newest_first
            .iter()
            .map(|held| held.json(&device_name(&held.key)))
            .collect()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn row(id: u64, state: &str, done: u64, total: u64) -> Row {
        (
            id,
            "phone-key".into(),
            true,
            state.into(),
            done,
            total,
            String::new(),
        )
    }

    fn states(transfers: &Transfers) -> Vec<(u64, String)> {
        transfers
            .json(&|_| "Phone".into())
            .iter()
            .map(|t| {
                (
                    t["id"].as_u64().unwrap(),
                    t["state"].as_str().unwrap().to_string(),
                )
            })
            .collect()
    }

    #[test]
    fn rows_merge_by_id_and_the_newest_comes_first() {
        let mut transfers = Transfers::default();
        assert_eq!(transfers.merge(row(1, "sending", 0, 10)), Arrival::New);
        assert_eq!(transfers.merge(row(2, "sending", 0, 10)), Arrival::New);
        assert_eq!(transfers.merge(row(1, "done", 10, 10)), Arrival::Known);
        assert_eq!(
            states(&transfers),
            [(2, "sending".into()), (1, "done".into())]
        );
        assert_eq!(transfers.finished(), 1);
    }

    #[test]
    fn each_transfer_has_its_second_line_ready() {
        let mut transfers = Transfers::default();
        transfers.merge((
            1,
            "k".into(),
            true,
            "sending".into(),
            312_000_000,
            840_000_000,
            String::new(),
        ));
        transfers.merge((
            2,
            "k".into(),
            false,
            "done".into(),
            6_100_000,
            6_100_000,
            "/d/a.jpg".into(),
        ));
        transfers.merge((
            3,
            "k".into(),
            true,
            "canceled".into(),
            1_000_000,
            4_000_000,
            String::new(),
        ));
        transfers.merge((
            4,
            "k".into(),
            true,
            "failed".into(),
            0,
            9,
            "the link dropped".into(),
        ));
        let lines: Vec<(Value, Value)> = transfers
            .json(&|_| "Tab".into())
            .iter()
            .map(|t| (t["detail"].clone(), t["sized"].clone()))
            .collect();
        assert_eq!(
            lines,
            [
                (json!("Failed · the link dropped"), json!(false)),
                (json!("Cancelled"), json!(true)),
                (json!(""), json!(true)),
                (json!("To Tab"), json!(true)),
            ]
        );
    }

    #[test]
    fn only_a_received_file_names_where_it_was_saved() {
        let mut transfers = Transfers::default();
        transfers.merge((1, "k".into(), false, "done".into(), 9, 9, "/d/a.jpg".into()));
        transfers.merge((
            2,
            "k".into(),
            false,
            "receiving".into(),
            1,
            9,
            String::new(),
        ));
        transfers.merge(row(3, "done", 9, 9));
        let paths: Vec<Value> = transfers
            .json(&|_| "Tab".into())
            .iter()
            .map(|t| t["path"].clone())
            .collect();
        assert_eq!(paths, [Value::Null, Value::Null, json!("/d/a.jpg")]);
    }

    #[test]
    fn a_transfer_is_stamped_once_when_it_ends() {
        let mut transfers = Transfers::default();
        let ended = |transfers: &Transfers| transfers.json(&|_| "Tab".into())[0]["ended"].clone();
        transfers.merge(row(1, "sending", 1, 9));
        assert_eq!(ended(&transfers), Value::Null);
        transfers.merge(row(1, "done", 9, 9));
        let stamp = ended(&transfers);
        assert!(stamp.as_i64().is_some_and(|ms| ms > 0));
        transfers.merge(row(1, "done", 9, 9));
        assert_eq!(ended(&transfers), stamp);
    }

    #[test]
    fn progress_spans_the_running_transfers_only() {
        let mut transfers = Transfers::default();
        assert!((transfers.progress() - NO_PROGRESS).abs() < f64::EPSILON);
        transfers.merge(row(1, "sending", 30, 100));
        transfers.merge(row(2, "sending", 70, 100));
        transfers.merge(row(3, "done", 5, 5));
        assert!((transfers.progress() - 0.5).abs() < f64::EPSILON);
    }

    #[test]
    fn a_name_told_before_the_first_row_is_kept_for_it() {
        let mut transfers = Transfers::default();
        transfers.name(7, "photo.jpg".into());
        transfers.merge(row(7, "sending", 0, 10));
        transfers.merge(row(7, "sending", 5, 10));
        assert_eq!(transfers.json(&|_| String::new())[0]["name"], "photo.jpg");
    }

    #[test]
    fn a_received_file_is_named_after_where_it_was_saved() {
        let mut transfers = Transfers::default();
        transfers.merge((
            4,
            "k".into(),
            false,
            "done".into(),
            9,
            9,
            "/home/x/Downloads/a b.pdf".into(),
        ));
        assert_eq!(transfers.json(&|_| String::new())[0]["name"], "a b.pdf");
        assert_eq!(
            transfers.saved_file(4),
            Some(Path::new("/home/x/Downloads/a b.pdf"))
        );
    }

    #[test]
    fn a_restarted_service_fails_what_it_no_longer_lists_and_clearing_keeps_running_ones() {
        let mut transfers = Transfers::default();
        transfers.merge(row(1, "sending", 0, 10));
        transfers.merge(row(2, "sending", 0, 10));
        transfers.merge(row(3, "refused", 0, 10));
        let new_keys =
            transfers.running_now(vec![row(2, "sending", 4, 10), row(5, "sending", 0, 1)]);
        assert_eq!(new_keys, ["phone-key"]);
        assert_eq!(
            states(&transfers),
            [
                (5, "sending".into()),
                (3, "refused".into()),
                (2, "sending".into()),
                (1, "failed".into())
            ]
        );
        transfers.clear_finished();
        assert_eq!(
            states(&transfers),
            [(5, "sending".into()), (2, "sending".into())]
        );
        assert!(transfers.is_running(2));
        assert!(!transfers.is_running(1));
    }
}
