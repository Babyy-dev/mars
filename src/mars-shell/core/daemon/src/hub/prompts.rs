use serde_json::{Value, json};

use mars_core_proto::patch;

struct OwnedRow {
    owner: String,
    row: Value,
}

#[derive(Default)]
pub(super) struct Prompts {
    rows: Vec<OwnedRow>,
    next: u64,
}

impl Prompts {
    pub(super) fn add(&mut self, owner: &str, kind: &str, fields: &Value) -> (String, Vec<Value>) {
        self.next += 1;
        let id = format!("p{}", self.next);
        let mut row = json!({"id": id, "kind": kind, "phase": "asking", "failed": 0});
        patch::apply(&mut row, fields);
        row["id"] = json!(id);
        self.rows.push(OwnedRow {
            owner: owner.to_string(),
            row,
        });
        (id, self.all())
    }

    pub(super) fn update(&mut self, id: &str, change: &Value) -> Option<Vec<Value>> {
        let owned = self.rows.iter_mut().find(|owned| owned.row["id"] == id)?;
        patch::apply(&mut owned.row, change);
        owned.row["id"] = json!(id);
        Some(self.all())
    }

    pub(super) fn remove(&mut self, id: &str) -> Option<Vec<Value>> {
        let at = self.rows.iter().position(|owned| owned.row["id"] == id)?;
        self.rows.remove(at);
        Some(self.all())
    }

    pub(super) fn remove_owned_by(&mut self, owner: &str) -> Option<Vec<Value>> {
        let before = self.rows.len();
        self.rows.retain(|owned| owned.owner != owner);
        (self.rows.len() != before).then(|| self.all())
    }

    pub(super) fn owner(&self, id: &str) -> Option<String> {
        self.rows
            .iter()
            .find(|owned| owned.row["id"] == id)
            .map(|owned| owned.owner.clone())
    }

    fn all(&self) -> Vec<Value> {
        self.rows.iter().map(|owned| owned.row.clone()).collect()
    }
}
