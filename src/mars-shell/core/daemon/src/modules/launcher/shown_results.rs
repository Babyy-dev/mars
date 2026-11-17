use std::collections::BTreeSet;
use std::collections::VecDeque;

use serde_json::Value;

use super::row::Row;
use crate::mailbox::CmdError;

const PUBLICATIONS_KEPT: usize = 8;

struct Published {
    generation: i64,
    rev: i64,
    rows: Vec<Row>,
}

#[derive(Default)]
pub(super) struct ShownResults {
    rev: i64,
    published: VecDeque<Published>,
    wire: Vec<Value>,
    armed: BTreeSet<String>,
}

pub(super) struct Found {
    pub row: Row,
    pub current: bool,
}

pub(super) enum Asked {
    Rev(i64),
    Generation(i64),
}

impl ShownResults {
    pub(super) fn show(&mut self, generation: i64, rows: Vec<Row>) {
        let wire: Vec<Value> = rows.iter().map(Row::wire).collect();
        let same_query = self
            .published
            .back()
            .is_some_and(|p| p.generation == generation);
        if same_query && wire == self.wire {
            return;
        }
        self.rev += 1;
        self.armed.clear();
        self.wire = wire;
        self.published.push_back(Published {
            generation,
            rev: self.rev,
            rows,
        });
        if self.published.len() > PUBLICATIONS_KEPT {
            self.published.pop_front();
        }
    }

    #[must_use]
    pub(super) fn first_id(&self) -> Option<&str> {
        self.wire.first()?.get("id")?.as_str()
    }

    #[must_use]
    pub(super) fn rev(&self) -> i64 {
        self.rev
    }

    #[must_use]
    pub(super) fn wire(&self) -> &[Value] {
        &self.wire
    }

    #[must_use]
    pub(super) fn armed(&self) -> Vec<&str> {
        self.armed.iter().map(String::as_str).collect()
    }

    #[must_use]
    pub(super) fn is_armed(&self, id: &str) -> bool {
        self.armed.contains(id)
    }

    pub(super) fn arm(&mut self, id: &str) {
        self.armed.insert(id.to_string());
    }

    pub(super) fn disarm(&mut self, id: &str) {
        self.armed.remove(id);
    }

    pub(super) fn find(&self, asked: &Asked, id: &str) -> Result<Found, CmdError> {
        let published = match asked {
            Asked::Rev(rev) => self.published.iter().find(|p| p.rev == *rev),
            Asked::Generation(generation) => self
                .published
                .iter()
                .rev()
                .find(|p| p.generation == *generation),
        }
        .ok_or_else(|| CmdError::not_found("those results aren't shown any more".into()))?;
        let row = published
            .rows
            .iter()
            .find(|r| r.key == id)
            .ok_or_else(|| CmdError::not_found(format!("no row {id}")))?;
        Ok(Found {
            row: row.clone(),
            current: published.rev == self.rev,
        })
    }
}
