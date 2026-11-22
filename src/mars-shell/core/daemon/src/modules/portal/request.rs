use std::sync::Arc;

use tokio::sync::Notify;

pub(super) struct Request {
    closed: Arc<Notify>,
}

impl Request {
    pub(super) fn new(closed: Arc<Notify>) -> Request {
        Request { closed }
    }
}

#[zbus::interface(name = "org.freedesktop.impl.portal.Request")]
impl Request {
    fn close(&self) {
        self.closed.notify_one();
    }
}
