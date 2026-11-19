use std::collections::BTreeSet;
use std::time::{Duration, Instant};

use jiff::tz::TimeZone;
use serde_json::{Map, Value, json};

use super::chats::{self, Chat, ChatList, Item, Shown, Vacancy, key};
use super::{Reader, Tag, availability, look, new_replies, now_s};
use crate::modules::vpn::model::truthy;
use crate::util::py;

const PEEK_ROWS: u32 = 7;
const WINDOW_PAGE: u32 = 80;
const RELOAD_SOON: Duration = Duration::from_millis(400);
const MOST_COUNTED: i64 = 999;

#[derive(Clone, Debug, PartialEq)]
pub(super) enum WindowFilter {
    Everything,
    Archived,
    Search(String),
    Folder(u32),
    Find(String),
}

#[derive(Clone, Debug, PartialEq)]
pub(super) enum Spec {
    Peek {
        limit: u32,
    },
    Window {
        view: String,
        limit: u32,
        filter: WindowFilter,
    },
}

impl Spec {
    fn parse(args: &[String]) -> Option<Spec> {
        let view = args.first()?.clone();
        let limit_or = |unsaid: u32| match args.get(1) {
            Some(n) => n.parse().ok().filter(|n| *n > 0),
            None => Some(unsaid),
        };
        if view == "peek" {
            return match args.len() {
                1 | 2 => Some(Spec::Peek {
                    limit: limit_or(PEEK_ROWS)?,
                }),
                _ => None,
            };
        }
        let limit = limit_or(WINDOW_PAGE)?;
        let rest = args
            .get(3..)
            .filter(|rest| !rest.is_empty())
            .map(|rest| rest.join("/"));
        let filter = match (args.get(2).map(String::as_str), rest.as_ref()) {
            (None, _) => WindowFilter::Everything,
            (Some("archived"), None) => WindowFilter::Archived,
            (Some("search"), Some(query)) => match py::strip(query) {
                "" => WindowFilter::Everything,
                query => WindowFilter::Search(query.to_string()),
            },
            (Some("folder"), Some(folder)) if args.len() == 4 => match folder.parse().ok()? {
                0 => WindowFilter::Everything,
                folder => WindowFilter::Folder(folder),
            },
            (Some("find"), Some(query)) if is_account(&view) => match py::strip(query) {
                "" => WindowFilter::Everything,
                query => WindowFilter::Find(query.to_string()),
            },
            _ => return None,
        };
        Some(Spec::Window {
            view,
            limit,
            filter,
        })
    }

    fn mixes_accounts(&self) -> bool {
        match self {
            Spec::Peek { .. } => true,
            Spec::Window { view, filter, .. } => {
                !is_account(view) && *filter == WindowFilter::Everything
            }
        }
    }

    fn limit(&self) -> u32 {
        match self {
            Spec::Peek { limit } | Spec::Window { limit, .. } => *limit,
        }
    }
}

pub(super) struct ChatsView {
    pub spec: Spec,
    pub list: ChatList,
    gathered: Vec<Chat>,
    pending: usize,
    asking: u64,
    full: bool,
    filled: Option<Filled>,
    pub listed: BTreeSet<String>,
    pub reload_at: Option<Instant>,
}

struct Filled {
    more: bool,
    badges: bool,
    vacancy: Option<Vacancy>,
}

impl ChatsView {
    fn new(spec: Spec) -> ChatsView {
        let list = match spec {
            Spec::Peek { limit } => ChatList::newest_first(limit as usize),
            Spec::Window { .. } => ChatList::pinned_first(),
        };
        ChatsView {
            spec,
            list,
            gathered: Vec::new(),
            pending: 0,
            asking: 0,
            full: false,
            filled: None,
            listed: BTreeSet::new(),
            reload_at: None,
        }
    }

    fn reload_soon(&mut self) {
        if self.reload_at.is_none() {
            self.reload_at = Some(Instant::now() + RELOAD_SOON);
        }
    }
}

impl Reader {
    pub(super) fn open_view(&mut self, topic: &str, args: &[String]) {
        let Some(spec) = Spec::parse(args) else {
            self.ctx.list(topic, Vec::new());
            return;
        };
        self.views.insert(topic.to_string(), ChatsView::new(spec));
        self.load(topic);
    }

    pub(super) fn load(&mut self, topic: &str) {
        let connected: Vec<String> = self
            .services()
            .iter()
            .filter(|s| s.state() == chats::CONNECTED)
            .map(|s| s.name.clone())
            .collect();
        self.asking += 1;
        let asking = self.asking;
        let Some(v) = self.views.get_mut(topic) else {
            return;
        };
        v.reload_at = None;
        v.gathered.clear();
        v.full = false;
        v.asking = asking;
        let services: Vec<String> = match &v.spec {
            Spec::Peek { .. } => connected.clone(),
            Spec::Window { view, .. } => connected
                .iter()
                .filter(|s| chats::view_includes(view, s, &self.hidden_in_all))
                .cloned()
                .collect(),
        };
        if matches!(v.spec, Spec::Peek { .. }) {
            v.listed = connected.into_iter().collect();
        }
        v.pending = services.len();
        if services.is_empty() {
            self.fill(topic);
            return;
        }
        let calls: Vec<(String, &'static str, Vec<Value>)> = services
            .into_iter()
            .map(|service| {
                let (method, args) = chats_call(&v.spec);
                (service, method, args)
            })
            .collect();
        for (service, method, args) in calls {
            let tag = Tag::Chats {
                topic: topic.to_string(),
                asking,
                service: service.clone(),
            };
            self.ask(&service, method, args, tag);
        }
    }

    pub(super) fn on_chats(
        &mut self,
        topic: &str,
        asking: u64,
        service: &str,
        rows: Vec<Map<String, Value>>,
    ) {
        let Some(v) = self.views.get_mut(topic) else {
            return;
        };
        if asking != v.asking {
            return;
        }
        v.full = v.full || rows.len() >= v.spec.limit() as usize;
        v.gathered.extend(rows.into_iter().map(|mut r| {
            r.insert("service".into(), service.into());
            r
        }));
        v.pending = v.pending.saturating_sub(1);
        if v.pending == 0 {
            self.fill(topic);
        }
    }

    fn fill(&mut self, topic: &str) {
        let Some(v) = self.views.get_mut(topic) else {
            return;
        };
        if v.spec.mixes_accounts() {
            v.gathered.retain(look::shown_beyond_its_account);
            v.gathered.iter_mut().for_each(new_replies::dress);
        }
        let filled = match &v.spec {
            Spec::Peek { limit } => {
                v.list.show(Shown::Flat(chats::peek_sort(&v.gathered)));
                Filled {
                    more: v.full || v.gathered.len() > *limit as usize,
                    badges: true,
                    vacancy: None,
                }
            }
            Spec::Window { view, filter, .. } => {
                let query = match filter {
                    WindowFilter::Search(query) | WindowFilter::Find(query) => query.as_str(),
                    _ => "",
                };
                let archived = *filter == WindowFilter::Archived;
                let window = chats::window(view, query, archived, &v.gathered);
                v.list.show(window.shown);
                Filled {
                    more: v.full,
                    badges: window.badges,
                    vacancy: Some(window.vacancy),
                }
            }
        };
        v.filled = Some(filled);
        self.publish_view(topic);
    }

    pub(super) fn publish_view(&self, topic: &str) {
        let Some(v) = self.views.get(topic) else {
            return;
        };
        let Some(filled) = &v.filled else {
            return;
        };
        let now = now_s();
        let mut rows: Vec<Value> = self.you_row(&v.spec).into_iter().collect();
        for item in v.list.items() {
            match item {
                Item::Heading(h) => {
                    rows.push(json!({"id": format!("#heading/{h}"), "type": "heading", "text": h}));
                }
                Item::Chat(k) => {
                    if let Some(chat) = v.list.chat(k) {
                        let mut row = chat_row(chat, filled.badges, now, &self.tz);
                        if filled.badges {
                            self.badge_picture(&mut row, &k.service);
                        }
                        if let (Some(a), Some(fields)) = (
                            self.chat_availability(&k.service, chat),
                            row.as_object_mut(),
                        ) {
                            availability::dress(fields, &a, now);
                        }
                        rows.push(row);
                    }
                }
            }
        }
        match &v.spec {
            Spec::Peek { .. } => {
                if rows.is_empty() {
                    rows.push(json!({"id": "#vacancy", "type": "vacancy", "text": chats::why_empty(&self.services())}));
                }
            }
            Spec::Window { .. } => {
                if let Some(vacancy) = filled.vacancy.as_ref().filter(|v| v.shown) {
                    rows.push(json!({"id": "#vacancy", "type": "vacancy", "text": vacancy.text}));
                }
            }
        }
        if filled.more {
            rows.push(json!({"id": "#more", "type": "more"}));
        }
        self.ctx.list(topic, rows);
    }

    fn badge_picture(&self, row: &mut Value, service: &str) {
        let picture = self
            .daemons
            .get(service)
            .map(|d| d.service.picture())
            .unwrap_or_default();
        if !picture.is_empty() {
            row["badge_picture"] = picture.into();
        }
    }

    pub(super) fn chat_changed(&mut self, chat: &Chat) {
        let k = key(chat);
        for topic in self.topic_names() {
            let v = self
                .views
                .get_mut(&topic)
                .expect("a listed topic is a view");
            if v.pending > 0 {
                for gathered in &mut v.gathered {
                    if key(gathered) == k {
                        gathered.clone_from(chat);
                    }
                }
            }
            if v.spec.mixes_accounts() && !look::shown_beyond_its_account(chat) {
                if v.list.has(&k) {
                    self.load(&topic);
                }
                continue;
            }
            let mut listed = chat.clone();
            if v.spec.mixes_accounts() {
                new_replies::dress(&mut listed);
            }
            if !matches!(v.spec, Spec::Peek { .. }) {
                self.window_chat_changed(&topic, &listed);
            } else if truthy(listed.get("archived")) || !v.list.update(listed) {
                self.load(&topic);
            } else {
                self.publish_view(&topic);
            }
        }
    }

    fn window_chat_changed(&mut self, topic: &str, chat: &Chat) {
        let k = &key(chat);
        let v = self.views.get_mut(topic).expect("a listed topic is a view");
        let Spec::Window { view, filter, .. } = &v.spec else {
            return;
        };
        if kept_as_answered(filter, &k.service) {
            if v.list.has(k) && v.list.update(chat.clone()) {
                self.publish_view(topic);
            }
            return;
        }
        let archived = truthy(chat.get("archived"));
        let searching = matches!(filter, WindowFilter::Search(_));
        if archived != (*filter == WindowFilter::Archived) {
            if v.list.has(k) {
                self.load(topic);
            }
            return;
        }
        if !chats::view_includes(view, &k.service, &self.hidden_in_all) {
            return;
        }
        if view == chats::YOU && !searching {
            if v.list.has(k) || look::for_you(chat) {
                v.list.update(chat.clone());
                v.reload_soon();
                self.publish_view(topic);
            }
            return;
        }
        if !searching && !v.list.update(chat.clone()) {
            self.load(topic);
            return;
        }
        if matches!(filter, WindowFilter::Folder(_)) {
            v.reload_soon();
        }
        if !searching {
            self.publish_view(topic);
        }
    }
}

fn chats_call(spec: &Spec) -> (&'static str, Vec<Value>) {
    match spec {
        Spec::Peek { limit } => ("ListChats", vec![(*limit).into(), "".into()]),
        Spec::Window { limit, filter, .. } => match filter {
            WindowFilter::Archived => ("ListArchived", vec![(*limit).into()]),
            WindowFilter::Folder(folder) => ("ListFolder", vec![(*folder).into(), (*limit).into()]),
            WindowFilter::Search(query) => {
                ("ListChats", vec![(*limit).into(), query.clone().into()])
            }
            WindowFilter::Find(query) => ("FindChats", vec![query.clone().into(), (*limit).into()]),
            WindowFilter::Everything => ("ListChats", vec![(*limit).into(), "".into()]),
        },
    }
}

fn is_account(view: &str) -> bool {
    view != chats::YOU && view != chats::ALL
}

fn kept_as_answered(filter: &WindowFilter, service: &str) -> bool {
    match filter {
        WindowFilter::Find(_) => true,
        WindowFilter::Folder(_) => look::app_of(service).is_mail(),
        WindowFilter::Everything | WindowFilter::Archived | WindowFilter::Search(_) => false,
    }
}

fn unread_count(unread: i64, marked: bool) -> String {
    if marked {
        String::new()
    } else if unread <= MOST_COUNTED {
        unread.to_string()
    } else {
        format!("{MOST_COUNTED}+")
    }
}

fn chat_row(chat: &Chat, badges: bool, now: i64, tz: &TimeZone) -> Value {
    let mut row = chat.clone();
    let service = look::text(chat, "service").to_string();
    row.insert("chat".into(), chat.get("id").cloned().unwrap_or_default());
    row.insert(
        "id".into(),
        format!("{service}/{}", look::text(chat, "id")).into(),
    );
    row.insert("type".into(), "chat".into());
    row.insert(
        "when".into(),
        look::when(look::int(chat.get("ts")), now, tz).into(),
    );
    let last = look::text(chat, "last");
    let line = if last.is_empty() {
        look::text(chat, "about")
    } else {
        last
    };
    row.insert("line".into(), look::plain(line).into());
    let unread = look::int(chat.get("unread"));
    let marked = truthy(chat.get("marked")) && unread == 0;
    row.insert("count".into(), unread_count(unread, marked).into());
    row.insert("count_shown".into(), (unread > 0 || marked).into());
    row.insert("dot".into(), marked.into());
    row.insert("for_you".into(), look::for_you(chat).into());
    row.insert("draft".into(), look::text(chat, "draft").into());
    if badges {
        let app = look::app_of(&service);
        row.insert("badge".into(), app.glyph.into());
        row.insert("badge_tint".into(), app.tint.into());
    }
    Value::Object(row)
}
