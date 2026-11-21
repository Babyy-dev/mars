#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Debug, Default)]
pub(crate) struct Position {
    pub(crate) file: usize,
    pub(crate) offset: u64,
}

impl Position {
    pub(crate) fn start_of(file: usize) -> Self {
        Self { file, offset: 0 }
    }
}

pub(crate) struct Layout {
    sizes: Vec<u64>,
    starts: Vec<u64>,
    total: u64,
}

impl Layout {
    pub(crate) fn new(sizes: Vec<u64>) -> Option<Self> {
        let mut starts = Vec::with_capacity(sizes.len());
        let mut total: u64 = 0;
        for &size in &sizes {
            starts.push(total);
            total = total.checked_add(size)?;
        }
        Some(Self {
            sizes,
            starts,
            total,
        })
    }

    pub(crate) fn count(&self) -> usize {
        self.sizes.len()
    }

    pub(crate) fn total(&self) -> u64 {
        self.total
    }

    pub(crate) fn size(&self, file: usize) -> u64 {
        self.sizes[file]
    }

    pub(crate) fn end(&self) -> Position {
        Position::start_of(self.count())
    }

    pub(crate) fn bytes_before(&self, at: Position) -> u64 {
        self.starts
            .get(at.file)
            .map_or(self.total, |start| start + at.offset)
    }

    pub(crate) fn after(&self, file: usize, end_offset: u64) -> Position {
        if end_offset >= self.sizes[file] {
            Position::start_of(file + 1)
        } else {
            Position {
                file,
                offset: end_offset,
            }
        }
    }

    pub(crate) fn holds(&self, file: usize, offset: u64, length: u64) -> bool {
        self.sizes
            .get(file)
            .is_some_and(|&size| offset.checked_add(length).is_some_and(|end| end <= size))
    }
}
