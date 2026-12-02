use std::collections::BTreeSet;
use std::sync::LazyLock;

use tokio::sync::watch;

static BEING_BUILT: LazyLock<watch::Sender<BTreeSet<String>>> =
    LazyLock::new(|| watch::Sender::new(BTreeSet::new()));

pub(super) struct BuildClaim {
    name: String,
}

impl BuildClaim {
    pub(super) async fn claimed(name: &str) -> BuildClaim {
        let mut claims = BEING_BUILT.subscribe();
        loop {
            claims
                .wait_for(|names| !names.contains(name))
                .await
                .expect("the claims live as long as the process");
            if BEING_BUILT.send_if_modified(|names| names.insert(name.to_string())) {
                return BuildClaim {
                    name: name.to_string(),
                };
            }
        }
    }
}

impl Drop for BuildClaim {
    fn drop(&mut self) {
        BEING_BUILT.send_modify(|names| {
            names.remove(&self.name);
        });
    }
}

#[must_use]
pub(super) fn names_being_built() -> Vec<String> {
    BEING_BUILT.borrow().iter().cloned().collect()
}
