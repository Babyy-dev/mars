use tokio::sync::watch;

#[derive(Clone)]
pub(crate) struct TrashNews {
    touched: watch::Sender<()>,
}

impl Default for TrashNews {
    fn default() -> TrashNews {
        TrashNews {
            touched: watch::Sender::new(()),
        }
    }
}

impl TrashNews {
    pub(crate) fn touched(&self) {
        self.touched.send_replace(());
    }

    #[must_use]
    pub(crate) fn follow(&self) -> watch::Receiver<()> {
        self.touched.subscribe()
    }
}
