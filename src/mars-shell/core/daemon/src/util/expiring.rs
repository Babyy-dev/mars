use std::time::Duration;

use tokio::time::Instant;

#[derive(Clone, Debug)]
pub(crate) struct Expiring {
    pub text: String,
    pub until: Instant,
}

impl Expiring {
    #[must_use]
    pub(crate) fn lasting(text: String, lasts: Duration) -> Expiring {
        Expiring {
            text,
            until: Instant::now() + lasts,
        }
    }

    #[must_use]
    pub(crate) fn is_live(&self, now: Instant) -> bool {
        self.until > now
    }
}
