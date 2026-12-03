use std::collections::VecDeque;
use std::time::Duration;

use serde_json::Value;
use serde_json::json;

use super::sampler::Usage;

const MOMENTS_KEPT: usize = 60;
const FULL_SHARE: f64 = 100.0;

#[derive(Clone, Copy, Debug)]
pub(super) struct Contender<'row> {
    pub id: &'row str,
    pub name: &'row str,
    pub usage: Usage,
}

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub(super) struct GaugeLevels {
    pub cpu: f64,
    pub memory: f64,
    pub gpu: f64,
}

#[derive(Clone, Debug, PartialEq)]
struct Top {
    id: String,
    name: String,
    amount: f64,
}

#[derive(Clone, Debug, PartialEq)]
struct Moment {
    level: f64,
    top: Option<Top>,
}

#[derive(Debug, Default)]
pub(super) struct LastMinute {
    moments: VecDeque<Moment>,
}

impl LastMinute {
    fn push(&mut self, moment: Moment) {
        if self.moments.len() == MOMENTS_KEPT {
            self.moments.pop_front();
        }
        self.moments.push_back(moment);
    }

    #[must_use]
    pub(super) fn to_json(&self) -> Value {
        let levels: Vec<f64> = self.moments.iter().map(|moment| moment.level).collect();
        let tops: Vec<Value> = self
            .moments
            .iter()
            .map(|moment| {
                moment.top.as_ref().map_or(
                    Value::Null,
                    |top| json!({"id": top.id, "name": top.name, "amount": top.amount}),
                )
            })
            .collect();
        json!({"levels": levels, "tops": tops})
    }
}

#[derive(Debug, Default)]
pub(super) struct History {
    pub cpu: LastMinute,
    pub memory: LastMinute,
    pub gpu: LastMinute,
}

impl History {
    pub(super) fn record(
        &mut self,
        levels: GaugeLevels,
        contenders: &[Contender<'_>],
        elapsed: Duration,
    ) {
        if elapsed.is_zero() {
            return;
        }
        self.cpu.push(Moment {
            level: levels.cpu,
            top: top_of(contenders, |usage| usage.cpu_share * FULL_SHARE),
        });
        self.memory.push(Moment {
            level: levels.memory,
            top: top_of(contenders, |usage| usage.memory_bytes as f64),
        });
        self.gpu.push(Moment {
            level: levels.gpu,
            top: top_of(contenders, |usage| usage.gpu_share * FULL_SHARE),
        });
    }
}

fn top_of(contenders: &[Contender<'_>], amount_of: impl Fn(&Usage) -> f64) -> Option<Top> {
    let (contender, amount) = contenders
        .iter()
        .map(|contender| (contender, amount_of(&contender.usage)))
        .max_by(|(_, left), (_, right)| left.total_cmp(right))?;
    (amount > 0.0).then(|| Top {
        id: contender.id.to_string(),
        name: contender.name.to_string(),
        amount,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    const A_SECOND: Duration = Duration::from_secs(1);

    fn contender(id: &str, cpu_share: f64, memory_bytes: u64) -> Contender<'_> {
        Contender {
            id,
            name: id,
            usage: Usage {
                cpu_share,
                memory_bytes,
                ..Usage::default()
            },
        }
    }

    fn levels(cpu: f64) -> GaugeLevels {
        GaugeLevels {
            cpu,
            ..GaugeLevels::default()
        }
    }

    #[test]
    fn the_last_minute_keeps_sixty_moments_and_drops_the_oldest() {
        let mut history = History::default();
        for second in 0..61 {
            history.record(levels(f64::from(second)), &[], A_SECOND);
        }
        let shown = history.cpu.to_json();
        let shown_levels = shown["levels"].as_array().unwrap();
        assert_eq!(shown_levels.len(), 60);
        assert_eq!(shown_levels[0], 1.0);
        assert_eq!(shown_levels[59], 60.0);
    }

    #[test]
    fn the_top_is_the_row_using_the_most_of_each_gauge() {
        let mut history = History::default();
        let rows = [
            contender("app/ghostty", 0.5, 100),
            contender("app/zen", 0.25, 4_000),
        ];
        history.record(levels(0.1), &rows, A_SECOND);
        assert_eq!(
            history.cpu.to_json()["tops"][0],
            json!({"id": "app/ghostty", "name": "app/ghostty", "amount": 50.0})
        );
        assert_eq!(history.memory.to_json()["tops"][0]["id"], "app/zen");
        assert_eq!(history.memory.to_json()["tops"][0]["amount"], 4000.0);
    }

    #[test]
    fn no_row_is_the_top_when_none_uses_any() {
        let mut history = History::default();
        let rows = [
            contender("app/ghostty", 0.0, 0),
            contender("app/zen", 0.0, 0),
        ];
        history.record(levels(0.0), &rows, A_SECOND);
        assert_eq!(history.gpu.to_json()["tops"], json!([null]));
        assert_eq!(history.cpu.to_json()["tops"], json!([null]));
    }

    #[test]
    fn a_tick_without_an_interval_records_nothing() {
        let mut history = History::default();
        history.record(levels(0.5), &[contender("app/zen", 0.5, 1)], Duration::ZERO);
        assert_eq!(history.cpu.to_json(), json!({"levels": [], "tops": []}));
        assert_eq!(history.memory.to_json(), json!({"levels": [], "tops": []}));
    }

    #[test]
    fn levels_and_tops_have_one_entry_per_recorded_second() {
        let mut history = History::default();
        let rows = [contender("app/zen", 0.3, 10)];
        for _ in 0..3 {
            history.record(levels(0.3), &rows, A_SECOND);
        }
        history.record(levels(0.0), &[], A_SECOND);
        let shown = history.memory.to_json();
        assert_eq!(shown["levels"].as_array().unwrap().len(), 4);
        assert_eq!(shown["tops"].as_array().unwrap().len(), 4);
        assert_eq!(shown["tops"][3], Value::Null);
    }
}
