use std::num::NonZeroU64;
use std::time::Duration;

use crate::totals::Totals;

const BYTES_PER_MEGABYTE: u64 = 1_000_000;
const DAY: Duration = Duration::from_hours(24);

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(crate) struct Limits {
    pub megabytes: Option<NonZeroU64>,
    pub files: Option<NonZeroU64>,
    pub age_days: Option<NonZeroU64>,
}

impl Limits {
    #[must_use]
    pub(crate) fn too_old(&self, unused_for: Duration) -> bool {
        self.age_days
            .is_some_and(|age_days| unused_for > days(age_days))
    }

    #[must_use]
    pub(crate) fn exceeded_by(&self, totals: Totals) -> bool {
        let too_big = self.megabytes.is_some_and(|megabytes| {
            totals.bytes > megabytes.get().saturating_mul(BYTES_PER_MEGABYTE)
        });
        let too_many = self.files.is_some_and(|files| totals.files > files.get());
        too_big || too_many
    }
}

#[must_use]
pub(crate) fn days(count: NonZeroU64) -> Duration {
    Duration::from_secs(count.get().saturating_mul(DAY.as_secs()))
}
