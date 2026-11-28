use crate::survey::CachedFile;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(crate) struct Totals {
    pub bytes: u64,
    pub files: u64,
}

impl Totals {
    #[must_use]
    pub(crate) fn of(files: &[CachedFile]) -> Totals {
        let mut totals = Totals::default();
        for file in files {
            totals.add(file);
        }
        totals
    }

    pub(crate) fn add(&mut self, file: &CachedFile) {
        self.bytes += file.bytes;
        self.files += 1;
    }

    pub(crate) fn subtract(&mut self, file: &CachedFile) {
        self.bytes -= file.bytes;
        self.files -= 1;
    }
}
