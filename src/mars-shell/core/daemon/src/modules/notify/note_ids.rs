use std::collections::{BTreeSet, HashMap};

pub(super) struct NoteIds {
    live: BTreeSet<u32>,
    sync_keys: HashMap<String, u32>,
    next: u32,
}

impl Default for NoteIds {
    fn default() -> NoteIds {
        NoteIds {
            live: BTreeSet::new(),
            sync_keys: HashMap::new(),
            next: 1,
        }
    }
}

impl NoteIds {
    fn take(&mut self) -> u32 {
        let id = self.next;
        self.next = (self.next % u32::MAX) + 1;
        id
    }

    #[cfg(test)]
    pub(super) fn set_next(&mut self, id: u32) {
        self.next = id;
    }

    #[must_use]
    pub(super) fn live_with_key(&self, key: &str) -> Option<u32> {
        self.sync_keys
            .get(key)
            .copied()
            .filter(|id| self.live.contains(id))
    }

    pub(super) fn assign(&mut self, replaces: u32, key: Option<&str>) -> u32 {
        let live_same_key = key.and_then(|key| self.live_with_key(key));
        let replaces = match live_same_key {
            Some(same) if !self.live.contains(&replaces) => same,
            _ => replaces,
        };
        let id = if self.live.contains(&replaces) {
            replaces
        } else {
            self.take()
        };
        if let Some(key) = key {
            self.sync_keys.insert(key.to_string(), id);
        }
        id
    }

    pub(super) fn assign_live(&mut self, key: Option<String>) -> u32 {
        let live_same_key = key.as_deref().and_then(|key| self.live_with_key(key));
        let id = live_same_key.unwrap_or_else(|| self.take());
        if let Some(key) = key {
            self.sync_keys.insert(key, id);
        }
        self.live.insert(id);
        id
    }

    pub(super) fn make_live(&mut self, id: u32) {
        self.live.insert(id);
    }

    #[must_use]
    pub(super) fn is_live(&self, id: u32) -> bool {
        self.live.contains(&id)
    }

    pub(super) fn end(&mut self, id: u32) -> bool {
        if !self.live.remove(&id) {
            return false;
        }
        self.sync_keys.retain(|_, keyed| *keyed != id);
        true
    }
}
