pub(crate) struct Places {
    counts: Vec<usize>,
}

impl Places {
    pub(crate) fn new(len: usize) -> Places {
        Places {
            counts: vec![0; len + 1],
        }
    }

    pub(crate) fn fill(&mut self, slot: usize) {
        let mut node = slot + 1;
        while node < self.counts.len() {
            self.counts[node] += 1;
            node += node & node.wrapping_neg();
        }
    }

    pub(crate) fn empty(&mut self, slot: usize) {
        let mut node = slot + 1;
        while node < self.counts.len() {
            self.counts[node] -= 1;
            node += node & node.wrapping_neg();
        }
    }

    pub(crate) fn filled_before(&self, slot: usize) -> usize {
        let mut node = slot;
        let mut filled = 0;
        while node > 0 {
            filled += self.counts[node];
            node -= node & node.wrapping_neg();
        }
        filled
    }
}
