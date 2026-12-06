use std::path::PathBuf;
use std::sync::Arc;

use mars_core_proto::topic;
use serde_json::{Map, Value, json};

use super::super::mime::{Kind, MimeDb};
use super::batch::{Batch, Gathering, Item, NotGathered};
use super::checks::{Row, checked};
use super::facts::{FactCache, Needs};
use super::namer::{self, Named, Namer};
use super::naming_all::NamingAll;
use super::planned::{PlannedRename, Refusal, planned_renames};
use super::rule::{Detail, FactSource, PieceKind, Rule};
use super::shown_plans::{Revision, ShownPlan, ShownPlans};
use crate::hub::Hub;
use crate::util::jobs::StopFlag;
use crate::util::wire_path::wire_path;

pub(crate) const ROWS_FAMILY: &str = "files.renaming";
pub(crate) const STATE_FAMILY: &str = "files.renaming_state";
const EXAMPLE_READS: usize = 8;

pub(crate) struct Preview {
    pub id: String,
    pub paths: Vec<PathBuf>,
    pub rule: Rule,
    pub mime: Arc<MimeDb>,
    pub facts: Arc<FactCache>,
    pub hub: Hub,
    pub revision: Revision,
    pub plans: ShownPlans,
}

struct Topics<'run> {
    hub: &'run Hub,
    rows: String,
    state: String,
    revision: Revision,
    stop: &'run StopFlag,
}

impl Preview {
    pub(crate) fn show_waiting(&self) {
        self.topics(&StopFlag::default()).waiting(self.rule.inside);
    }

    fn topics<'run>(&'run self, stop: &'run StopFlag) -> Topics<'run> {
        Topics {
            hub: &self.hub,
            rows: topic::join(ROWS_FAMILY, &[&self.id]),
            state: topic::join(STATE_FAMILY, &[&self.id]),
            revision: self.revision,
            stop,
        }
    }

    fn keep_plan(&self, renames: Result<Vec<PlannedRename>, Refusal>, stop: &StopFlag) {
        if stop.is_set() {
            return;
        }
        let plan = ShownPlan {
            revision: self.revision,
            chosen: self.paths.clone(),
            renames,
        };
        self.plans.keep(&self.id, plan);
    }

    pub(crate) fn run(self, stop: &StopFlag) {
        let topics = self.topics(stop);
        let mut counted = |inside: usize| topics.counted(inside);
        let gathered = Batch::gathered(
            &self.paths,
            &self.rule,
            &mut Gathering {
                mime: &self.mime,
                stop,
                counted: &mut counted,
            },
        );
        let batch = match gathered {
            Ok(batch) => batch,
            Err(NotGathered::Stopped) => return,
            Err(NotGathered::InsideAnArchive) => {
                let shown = Refusal::InsideAnArchive.to_string();
                self.keep_plan(Err(Refusal::InsideAnArchive), stop);
                return topics.refused(&shown);
            }
        };
        let namer = match Namer::new(&self.rule) {
            Ok(namer) => namer,
            Err(bad) => {
                let shown = bad.to_string();
                self.keep_plan(Err(Refusal::BadPattern(shown.clone())), stop);
                return topics.unchanged(&batch, &shown);
            }
        };
        let naming = NamingAll {
            batch: &batch,
            namer: &namer,
            facts: &self.facts,
        };
        let change = self.rule.change;
        let mut shown = |named: &[Named]| {
            topics.publish(&batch, &checked(&batch, named, change), None);
        };
        let Some(named) = naming.named(stop, &mut shown) else {
            return;
        };
        let rows = checked(&batch, &named, change);
        let found = examples(&batch, &namer, &self.facts);
        self.keep_plan(planned_renames(&batch, &rows), stop);
        topics.publish(&batch, &rows, Some(found));
    }
}

struct PieceExamples {
    examples: Map<String, Value>,
    have: Map<String, Value>,
}

impl Topics<'_> {
    fn waiting(&self, inside: bool) {
        let inside = inside.then_some(0);
        let shown_before = self
            .hub
            .get(&self.state)
            .is_some_and(|shown| shown.is_object());
        if shown_before {
            let change = json!({"ready": false, "error": null, "inside": inside});
            return self.hub.merge_state(&self.state, &change);
        }
        self.hub.set_state(
            &self.state,
            json!({
                "ready": false, "items": 0, "changed": 0, "bad": 0, "error": null,
                "inside": inside, "capped": false, "examples": {}, "have": {},
            }),
        );
    }

    fn counted(&self, inside: usize) {
        if !self.stop.is_set() {
            self.hub
                .merge_state(&self.state, &json!({"inside": inside}));
        }
    }

    fn refused(&self, error: &str) {
        if self.stop.is_set() {
            return;
        }
        self.hub.set_list(&self.rows, Vec::new());
        self.hub.merge_state(
            &self.state,
            &json!({"ready": true, "error": error, "revision": self.revision.0}),
        );
    }

    fn unchanged(&self, batch: &Batch, error: &str) {
        self.publish(batch, &[], None);
        if !self.stop.is_set() {
            self.hub.merge_state(
                &self.state,
                &json!({"ready": true, "error": error, "revision": self.revision.0}),
            );
        }
    }

    fn publish(&self, batch: &Batch, rows: &[Row], found: Option<PieceExamples>) {
        if self.stop.is_set() {
            return;
        }
        let named_yet = rows.iter().map(Some).chain(std::iter::repeat(None));
        let shown = batch.items.iter().zip(named_yet).map(row_value).collect();
        self.hub.set_list(&self.rows, shown);
        let counts = json!({
            "items": batch.items.len(),
            "changed": rows.iter().filter(|row| row.changed).count(),
            "bad": rows.iter().filter(|row| row.bad.is_some()).count(),
            "inside": batch.inside,
            "capped": batch.capped,
        });
        let Some(found) = found else {
            return self.hub.merge_state(&self.state, &counts);
        };
        let mut state = counts;
        state["ready"] = json!(true);
        state["revision"] = json!(self.revision.0);
        state["error"] = Value::Null;
        state["examples"] = Value::Object(found.examples);
        state["have"] = Value::Object(found.have);
        self.hub.set_state(&self.state, state);
    }
}

fn row_value((item, row): (&Item, Option<&Row>)) -> Value {
    let path = wire_path(&item.path);
    let Some(row) = row else {
        return json!({
            "id": path, "path": path, "where": item.under, "kind": item.kind.as_str(),
            "mime": item.mime, "name": item.shown_name, "new_name": item.shown_name, "changed": false,
            "bad": null, "warns": [], "note": null,
        });
    };
    json!({
        "id": path,
        "path": path,
        "where": item.under,
        "kind": item.kind.as_str(),
        "mime": item.mime,
        "name": item.shown_name,
        "new_name": row.new_name.to_string_lossy(),
        "changed": row.changed,
        "bad": row.bad,
        "warns": row.warns,
        "note": row.note,
    })
}

fn examples(batch: &Batch, namer: &Namer, facts: &FactCache) -> PieceExamples {
    let rule = namer.rule();
    let mut found = PieceExamples {
        examples: Map::new(),
        have: Map::new(),
    };
    for kind in PieceKind::ALL {
        let detail = rule.detail_of(kind);
        let used = detail.is_some();
        let detail = detail.cloned().unwrap_or_else(|| Detail::plain(kind));
        let read = |item: &&Item| used || reads_for_examples(kind, item);
        let reads = if used { usize::MAX } else { EXAMPLE_READS };
        let values: Vec<String> = batch
            .items
            .iter()
            .filter(read)
            .take(reads)
            .filter_map(|item| example_of(&detail, namer, item, facts))
            .filter(|value| !value.is_empty())
            .collect();
        if let Some(first) = values.first() {
            found.examples.insert(kind.key().to_owned(), json!(first));
        }
        if used {
            found
                .have
                .insert(kind.key().to_owned(), json!(values.len()));
        }
    }
    found
}

fn reads_for_examples(kind: PieceKind, item: &Item) -> bool {
    match kind.source() {
        Some(FactSource::Photo) => item.is_regular(Kind::Image),
        Some(FactSource::Song) => item.is_regular(Kind::Audio),
        None => true,
    }
}

fn example_of(detail: &Detail, namer: &Namer, item: &Item, facts: &FactCache) -> Option<String> {
    match detail {
        Detail::Name(_) => Some(String::from_utf8_lossy(namer.changed_part(item)).into_owned()),
        Detail::Number(counter) => Some(counter.text_at(0)),
        other => {
            let needs = other
                .kind()
                .source()
                .map_or_else(Needs::default, |source| Needs::default().with(source));
            namer::detail_text(other, item, &facts.facts_of(item, needs))
        }
    }
}
