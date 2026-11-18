use std::collections::{BTreeMap, BTreeSet};
use std::time::{Duration, Instant};

use serde_json::{Map, Value};

use super::availability::{self, Availability};
use super::bridge::{self, BridgeError};
use super::chats::{ChatKey, Item};
use super::look::{self, int};
use super::{Ev, Reader, Tag, now_s};
use crate::util::send_if_listening;

const WATCH_SETTLE: Duration = Duration::from_secs(1);

type People = BTreeSet<String>;

#[derive(Default)]
pub(super) struct Watching {
    known: BTreeMap<String, BTreeMap<String, Availability>>,
    told: BTreeMap<String, People>,
    due: BTreeMap<String, Instant>,
    pub members: BTreeMap<ChatKey, Vec<String>>,
    pub marks_topics: BTreeMap<String, ChatKey>,
    expire_at: Option<Instant>,
}

impl Watching {
    pub(super) fn next_due(&self) -> Option<Instant> {
        self.due.values().copied().chain(self.expire_at).min()
    }

    pub(super) fn members_on_screen(&self) -> impl Iterator<Item = (&ChatKey, &Vec<String>)> {
        self.marks_topics
            .values()
            .filter_map(|key| self.members.get_key_value(key))
    }

    pub(super) fn known(&self, service: &str, person: &str) -> Option<&Availability> {
        self.known.get(service)?.get(person)
    }

    pub(super) fn forget(&mut self, service: &str) {
        self.told.remove(service);
        self.due.remove(service);
        self.known.remove(service);
        self.members.retain(|key, _| key.service != service);
    }

    fn differs(&self, service: &str, people: &People) -> bool {
        self.told
            .get(service)
            .map_or(!people.is_empty(), |told| told != people)
    }
}

impl Reader {
    fn watching_services(&self) -> Vec<String> {
        self.connected_names()
            .into_iter()
            .filter(|name| look::app_of(name).availability)
            .collect()
    }

    fn people_on_screen(&self) -> BTreeMap<String, People> {
        let mut people: BTreeMap<String, People> = BTreeMap::new();
        let mut see = |service: &str, person: &str| {
            if !person.is_empty() && look::app_of(service).availability {
                people
                    .entry(service.to_string())
                    .or_default()
                    .insert(person.to_string());
            }
        };
        for view in self.views.values() {
            for item in view.list.items() {
                let Item::Chat(key) = item else { continue };
                if let Some(chat) = view.list.chat(key) {
                    see(&key.service, availability::person(chat));
                }
            }
        }
        for (key, conversation) in &self.conversations {
            see(&key.service, availability::person(&conversation.model.chat));
        }
        for (key, members) in self.watching.members_on_screen() {
            for member in members {
                see(&key.service, member);
            }
        }
        people
    }

    fn shown_availability(&self) -> Vec<Availability> {
        let mut shown: Vec<Availability> = Vec::new();
        for view in self.views.values() {
            for item in view.list.items() {
                let Item::Chat(key) = item else { continue };
                let chat = view.list.chat(key);
                shown.extend(chat.and_then(|chat| self.chat_availability(&key.service, chat)));
            }
        }
        for (key, conversation) in &self.conversations {
            shown.extend(self.chat_availability(&key.service, &conversation.model.chat));
        }
        for (key, members) in self.watching.members_on_screen() {
            for member in members {
                shown.extend(self.watching.known(&key.service, member).cloned());
            }
        }
        shown
    }

    fn follow_expiry(&mut self) {
        let now = now_s();
        let soonest = self
            .shown_availability()
            .iter()
            .flat_map(|a| [int(a.get("status_until")), int(a.get("paused_until"))])
            .filter(|until| *until > now)
            .min();
        self.watching.expire_at = soonest.map(|until| {
            let wait = u64::try_from(until - now).unwrap_or_default();
            Instant::now() + Duration::from_secs(wait)
        });
    }

    pub(super) fn expire_due(&mut self, now: Instant) {
        if self.watching.expire_at.is_none_or(|at| at > now) {
            return;
        }
        self.watching.expire_at = None;
        let services: People = self.watching_services().into_iter().collect();
        for (topic, view) in &self.views {
            let shows = view.list.items().iter().any(|item| match item {
                Item::Chat(key) => services.contains(&key.service),
                Item::Heading(_) => false,
            });
            if shows {
                self.publish_view(topic);
            }
        }
        for key in self.conversations.keys() {
            if services.contains(&key.service) {
                self.publish_conversation(key);
            }
        }
        let marked: Vec<ChatKey> = self.watching.marks_topics.values().cloned().collect();
        for key in marked {
            self.publish_chat_marks(&key);
        }
    }

    pub(super) fn follow_watches(&mut self) {
        let services = self.watching_services();
        if services.is_empty() {
            return;
        }
        self.follow_expiry();
        let on_screen = self.people_on_screen();
        let nobody = People::new();
        let at = Instant::now() + WATCH_SETTLE;
        for service in services {
            let people = on_screen.get(&service).unwrap_or(&nobody);
            if self.watching.differs(&service, people) {
                self.watching.due.entry(service).or_insert(at);
            }
        }
    }

    pub(super) fn tell_watches_due(&mut self, now: Instant) {
        let due: Vec<String> = self
            .watching
            .due
            .extract_if(.., |_, at| *at <= now)
            .map(|(service, _)| service)
            .collect();
        if due.is_empty() {
            return;
        }
        let mut on_screen = self.people_on_screen();
        for service in due {
            let people = on_screen.remove(&service).unwrap_or_default();
            if self.connected(&service) && self.watching.differs(&service, &people) {
                self.tell_watch(&service, people);
            }
        }
    }

    fn tell_watch(&mut self, service: &str, people: People) {
        let told_before = self.watching.told.remove(service).unwrap_or_default();
        let newly: Vec<Value> = people
            .difference(&told_before)
            .map(|person| person.clone().into())
            .collect();
        let watched: Vec<Value> = people.iter().map(|person| person.clone().into()).collect();
        self.watch_then_ask(service, watched, newly);
        if let Some(known) = self.watching.known.get_mut(service) {
            known.retain(|person, _| people.contains(person));
        }
        self.watching.told.insert(service.to_string(), people);
    }

    fn watch_then_ask(&self, service: &str, watched: Vec<Value>, newly: Vec<Value>) {
        let Some(bus) = self.bus_of(service) else {
            return;
        };
        let watching = bridge::gate("Watch", self.ctx.acting()).is_ok();
        let (conn, tx) = (self.conn.clone(), self.tx.clone());
        let tag = Tag::Availability {
            service: service.to_string(),
        };
        self.ctx.spawn(async move {
            if watching
                && let Err(why) = bridge::call_json(&conn, &bus, "Watch", &[watched.into()]).await
            {
                log::info!("inbox: Watch: {why}");
            }
            if newly.is_empty() {
                return;
            }
            let answer = bridge::call_json(&conn, &bus, "Availability", &[newly.into()]).await;
            send_if_listening(&tx, Ev::Answer(tag, answer));
        });
    }

    pub(super) fn availability_came(
        &mut self,
        service: &str,
        person: &str,
        came: &Map<String, Value>,
    ) {
        if !look::app_of(service).availability || person.is_empty() {
            return;
        }
        let known = self
            .watching
            .known
            .entry(service.to_string())
            .or_default()
            .entry(person.to_string())
            .or_default();
        availability::learned(known, came);
        self.show_availability_of(service, &People::from([person.to_string()]));
    }

    pub(super) fn chat_availability_came(&mut self, service: &str, chat: &Map<String, Value>) {
        let person = availability::person(chat);
        let known = self
            .watching
            .known
            .get_mut(service)
            .and_then(|known| known.get_mut(person));
        if let Some(known) = known {
            availability::learned(known, chat);
        }
    }

    pub(super) fn got_availability(&mut self, service: &str, answer: Result<Value, BridgeError>) {
        let Ok(Value::Object(people)) = answer else {
            return;
        };
        let known = self.watching.known.entry(service.to_string()).or_default();
        let mut shown = People::new();
        for (person, came) in people {
            let Value::Object(came) = came else { continue };
            if !known.contains_key(&person) {
                let mut fresh = Availability::new();
                availability::learned(&mut fresh, &came);
                known.insert(person.clone(), fresh);
                shown.insert(person);
            }
        }
        self.show_availability_of(service, &shown);
    }

    fn show_availability_of(&self, service: &str, people: &People) {
        if people.is_empty() {
            return;
        }
        let shows = |chat: &Map<String, Value>| people.contains(availability::person(chat));
        for (topic, view) in &self.views {
            let listed = view.list.items().iter().any(|item| match item {
                Item::Chat(key) => key.service == service && view.list.chat(key).is_some_and(shows),
                Item::Heading(_) => false,
            });
            if listed {
                self.publish_view(topic);
            }
        }
        for (key, conversation) in &self.conversations {
            if key.service == service && shows(&conversation.model.chat) {
                self.publish_conversation(key);
            }
        }
        let marked: Vec<&ChatKey> = self
            .watching
            .members_on_screen()
            .filter(|(key, members)| {
                key.service == service && members.iter().any(|m| people.contains(m))
            })
            .map(|(key, _)| key)
            .collect();
        for key in marked {
            self.publish_chat_marks(key);
        }
    }

    pub(super) fn chat_availability(
        &self,
        service: &str,
        chat: &Map<String, Value>,
    ) -> Option<Availability> {
        let person = availability::person(chat);
        if !look::app_of(service).availability || person.is_empty() {
            return None;
        }
        Some(availability::overlaid(
            chat,
            self.watching.known(service, person),
        ))
    }
}

pub(super) fn marks_of(a: &Availability, now: i64) -> Map<String, Value> {
    let mut dressed = Map::new();
    availability::dress(&mut dressed, a, now);
    ["mark", "status_emoji", "status_emoji_file"]
        .into_iter()
        .filter_map(|key| Some((key.to_string(), dressed.remove(key)?)))
        .collect()
}

impl Reader {
    pub(super) fn dress_chat_state(
        &self,
        key: &ChatKey,
        chat: &Map<String, Value>,
        state: &mut Value,
    ) {
        if !look::app_of(&key.service).availability {
            return;
        }
        let now = now_s();
        let person = availability::person(chat);
        let a = availability::overlaid(chat, self.watching.known(&key.service, person));
        if let Some(shown_chat) = state.get_mut("chat").and_then(Value::as_object_mut) {
            shown_chat.extend(a.clone());
        }
        for (field, value) in marks_of(&a, now) {
            state[field] = value;
        }
        state["status_line"] = availability::status_line(&a, now, &self.tz).into();
    }
}
