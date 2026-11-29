use std::collections::HashMap;
use std::collections::HashSet;

use mars_store_catalog::IconHash;

const MAX_RUNNING: usize = 8;

#[derive(Clone, PartialEq, Eq, Hash, Debug)]
pub(crate) enum Image {
    Icon(IconHash),
    Shot(String),
}

impl Image {
    #[must_use]
    pub(crate) fn url(&self) -> String {
        match self {
            Image::Icon(icon) => icon.url(),
            Image::Shot(url) => url.clone(),
        }
    }
}

#[derive(Clone, PartialEq, Eq, Debug)]
pub(crate) enum Waiter {
    Topic(String),
    Call { id: u64, page: Option<String> },
}

impl Waiter {
    fn belongs_to(&self, topic: &str) -> bool {
        match self {
            Waiter::Topic(name) => name == topic,
            Waiter::Call { page, .. } => page.as_deref() == Some(topic),
        }
    }
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) enum Failure {
    Unreachable,
    Refused,
}

#[derive(Default)]
struct Wanted {
    waiters: Vec<Waiter>,
    started: bool,
}

#[derive(Default)]
pub(crate) struct ImageQueue {
    icons: Vec<Image>,
    shots: Vec<Image>,
    wanted: HashMap<Image, Wanted>,
    running: usize,
    refused_icons: HashSet<IconHash>,
}

impl ImageQueue {
    pub(crate) fn ask(&mut self, image: Image, waiter: Waiter) {
        if let Image::Icon(icon) = &image
            && self.refused_icons.contains(icon)
        {
            return;
        }
        let wanted = self.wanted.entry(image.clone()).or_default();
        if wanted.waiters.contains(&waiter) {
            return;
        }
        wanted.waiters.push(waiter);
        if wanted.started {
            return;
        }
        let stack = match image {
            Image::Icon(_) => &mut self.icons,
            Image::Shot(_) => &mut self.shots,
        };
        stack.retain(|queued| *queued != image);
        stack.push(image);
    }

    pub(crate) fn next_to_start(&mut self) -> Option<Image> {
        if self.running >= MAX_RUNNING {
            return None;
        }
        let image = self.icons.pop().or_else(|| self.shots.pop())?;
        self.running += 1;
        self.wanted.entry(image.clone()).or_default().started = true;
        Some(image)
    }

    pub(crate) fn finished(&mut self, image: &Image, saved: Result<(), Failure>) -> Vec<Waiter> {
        self.running -= 1;
        if let (Image::Icon(icon), Err(Failure::Refused)) = (image, saved) {
            self.refused_icons.insert(*icon);
        }
        self.wanted
            .remove(image)
            .map(|wanted| wanted.waiters)
            .unwrap_or_default()
    }

    pub(crate) fn forget(&mut self, topic: &str) -> Vec<u64> {
        let mut canceled = Vec::new();
        for wanted in self.wanted.values_mut().filter(|wanted| !wanted.started) {
            wanted.waiters.retain(|waiter| {
                if !waiter.belongs_to(topic) {
                    return true;
                }
                if let Waiter::Call { id, .. } = waiter {
                    canceled.push(*id);
                }
                false
            });
        }
        self.wanted.retain(|_, wanted| !wanted.waiters.is_empty());
        let wanted = &self.wanted;
        self.icons.retain(|image| wanted.contains_key(image));
        self.shots.retain(|image| wanted.contains_key(image));
        canceled
    }

    #[must_use]
    pub(crate) fn is_idle(&self) -> bool {
        self.running == 0 && self.icons.is_empty() && self.shots.is_empty()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn icon(seed: &[u8]) -> Image {
        Image::Icon(IconHash::of_png(seed))
    }

    fn shot(url: &str) -> Image {
        Image::Shot(url.to_string())
    }

    fn topic(name: &str) -> Waiter {
        Waiter::Topic(name.to_string())
    }

    fn call(id: u64, page: Option<&str>) -> Waiter {
        Waiter::Call {
            id,
            page: page.map(String::from),
        }
    }

    fn started(queue: &mut ImageQueue) -> Vec<Image> {
        std::iter::from_fn(|| queue.next_to_start()).collect()
    }

    #[test]
    fn newest_ask_starts_first() {
        let mut queue = ImageQueue::default();
        for seed in [b"a", b"b", b"c"] {
            queue.ask(icon(seed), topic("store.today"));
        }
        assert_eq!(
            started(&mut queue),
            vec![icon(b"c"), icon(b"b"), icon(b"a")]
        );
    }

    #[test]
    fn asking_again_while_queued_moves_it_to_the_top() {
        let mut queue = ImageQueue::default();
        queue.ask(icon(b"a"), topic("store.today"));
        queue.ask(icon(b"b"), topic("store.today"));
        queue.ask(icon(b"a"), topic("store.recent"));
        assert_eq!(started(&mut queue), vec![icon(b"a"), icon(b"b")]);
    }

    #[test]
    fn asking_again_for_the_same_topic_keeps_the_order() {
        let mut queue = ImageQueue::default();
        queue.ask(icon(b"a"), topic("store.today"));
        queue.ask(icon(b"b"), topic("store.today"));
        queue.ask(icon(b"a"), topic("store.today"));
        assert_eq!(started(&mut queue), vec![icon(b"b"), icon(b"a")]);
    }

    #[test]
    fn shots_start_after_every_icon() {
        let mut queue = ImageQueue::default();
        queue.ask(icon(b"a"), topic("store.today"));
        queue.ask(shot("https://shots/1.png"), call(1, None));
        queue.ask(icon(b"b"), topic("store.today"));
        assert_eq!(
            started(&mut queue),
            vec![icon(b"b"), icon(b"a"), shot("https://shots/1.png")]
        );
    }

    #[test]
    fn at_most_eight_fetch_at_once() {
        let mut queue = ImageQueue::default();
        for seed in 0..10_u8 {
            queue.ask(icon(&[seed]), topic("store.today"));
        }
        let first = started(&mut queue);
        assert_eq!(first.len(), MAX_RUNNING);
        queue.finished(&first[0], Ok(()));
        assert_eq!(started(&mut queue).len(), 1);
    }

    #[test]
    fn asking_for_a_fetch_in_flight_joins_it() {
        let mut queue = ImageQueue::default();
        let url = shot("https://shots/1.png");
        queue.ask(url.clone(), call(1, None));
        assert_eq!(started(&mut queue), vec![url.clone()]);
        queue.ask(url.clone(), call(2, None));
        assert!(started(&mut queue).is_empty());
        assert_eq!(
            queue.finished(&url, Ok(())),
            vec![call(1, None), call(2, None)]
        );
        assert!(queue.is_idle());
    }

    #[test]
    fn closing_a_page_drops_its_queued_shots_and_names_their_calls() {
        let mut queue = ImageQueue::default();
        queue.ask(shot("https://shots/1.png"), call(1, Some("store.app/a")));
        queue.ask(shot("https://shots/2.png"), call(2, None));
        assert_eq!(queue.forget("store.app/a"), vec![1]);
        assert_eq!(started(&mut queue), vec![shot("https://shots/2.png")]);
    }

    #[test]
    fn a_refused_icon_is_not_fetched_again_but_an_unreachable_one_is() {
        let mut queue = ImageQueue::default();
        queue.ask(icon(b"gone"), topic("store.today"));
        queue.ask(icon(b"offline"), topic("store.today"));
        for image in started(&mut queue) {
            let saved = if image == icon(b"gone") {
                Err(Failure::Refused)
            } else {
                Err(Failure::Unreachable)
            };
            queue.finished(&image, saved);
        }
        queue.ask(icon(b"gone"), topic("store.today"));
        queue.ask(icon(b"offline"), topic("store.today"));
        assert_eq!(started(&mut queue), vec![icon(b"offline")]);
    }
}
