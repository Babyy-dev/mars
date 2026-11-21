use std::collections::BTreeSet;
use std::time::Duration;
use std::time::Instant;

use super::app::App;

pub(super) const LINGER: Duration = Duration::from_secs(10);

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Holding {
    Focused,
    Until(Instant),
}

#[derive(Debug)]
struct Held {
    app: App,
    holding: Holding,
}

#[derive(Debug, Default)]
pub(super) struct Boosts {
    held: Vec<Held>,
}

impl Boosts {
    pub(super) fn focus(&mut self, app: Option<&App>, now: Instant) {
        for held in &mut self.held {
            if held.holding == Holding::Focused {
                held.holding = Holding::Until(now + LINGER);
            }
        }
        let Some(app) = app else {
            return;
        };
        self.held.retain(|held| held.app != *app);
        self.held.push(Held {
            app: app.clone(),
            holding: Holding::Focused,
        });
    }

    pub(super) fn forget_expired(&mut self, now: Instant) {
        self.held.retain(|held| match held.holding {
            Holding::Focused => true,
            Holding::Until(end) => end > now,
        });
    }

    #[must_use]
    pub(super) fn next_expiry(&self) -> Option<Instant> {
        self.held
            .iter()
            .filter_map(|held| match held.holding {
                Holding::Until(end) => Some(end),
                Holding::Focused => None,
            })
            .min()
    }

    #[must_use]
    pub(super) fn units(&self) -> BTreeSet<String> {
        self.held
            .iter()
            .flat_map(|held| held.app.units())
            .map(String::from)
            .collect()
    }
}

#[cfg(test)]
mod tests {
    use std::path::PathBuf;

    use super::*;

    fn app(scope: &str, slices: &[&str]) -> App {
        App {
            scope: scope.into(),
            slices: slices.iter().map(|slice| (*slice).to_string()).collect(),
            cgroup: PathBuf::from("/cg").join(scope),
        }
    }

    fn units(boosts: &Boosts) -> Vec<String> {
        boosts.units().into_iter().collect()
    }

    #[test]
    fn an_app_keeps_its_boost_for_the_linger_after_losing_focus() {
        let start = Instant::now();
        let editor = app("editor.scope", &["app-graphical.slice"]);
        let mut boosts = Boosts::default();
        boosts.focus(Some(&editor), start);
        boosts.focus(None, start + Duration::from_secs(1));
        assert_eq!(
            boosts.next_expiry(),
            Some(start + Duration::from_secs(1) + LINGER)
        );
        boosts.forget_expired(start + LINGER);
        assert_eq!(units(&boosts), ["app-graphical.slice", "editor.scope"]);
        boosts.forget_expired(start + Duration::from_secs(1) + LINGER);
        assert!(units(&boosts).is_empty());
        assert_eq!(boosts.next_expiry(), None);
    }

    #[test]
    fn a_shared_slice_stays_boosted_while_any_app_under_it_is() {
        let start = Instant::now();
        let editor = app("editor.scope", &["app-graphical.slice"]);
        let compiler = app("compiler.scope", &[]);
        let mut boosts = Boosts::default();
        boosts.focus(Some(&editor), start);
        boosts.focus(Some(&compiler), start);
        boosts.forget_expired(start + LINGER);
        assert_eq!(units(&boosts), ["compiler.scope"]);
    }

    #[test]
    fn focusing_a_lingering_app_again_holds_it_without_end() {
        let start = Instant::now();
        let editor = app("editor.scope", &[]);
        let browser = app("browser.scope", &[]);
        let mut boosts = Boosts::default();
        boosts.focus(Some(&editor), start);
        boosts.focus(Some(&browser), start);
        boosts.focus(Some(&editor), start);
        boosts.forget_expired(start + LINGER * 3);
        assert_eq!(units(&boosts), ["editor.scope"]);
    }
}
