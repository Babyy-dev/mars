use std::collections::{BTreeMap, HashMap};
use std::ffi::OsString;
use std::os::unix::ffi::OsStringExt;
use std::time::{Duration, UNIX_EPOCH};

use serde_json::Value;

use super::super::listing::{Contents, Entry, Listing};
use super::super::mime::{self, MimeDb};
use super::names::{Legacy, Spelling, is_within, shown_path, spelling_of};
use super::path::parent_and_name;
use super::rebuild::Tool;
use crate::util::wire_path::path_from_wire;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum NodeKind {
    File,
    Folder,
    Link,
    Other,
}

#[derive(Clone, Copy, Debug)]
pub(crate) struct Node {
    pub kind: NodeKind,
    pub size: Option<u64>,
    pub modified_ms: u64,
    pub encrypted: bool,
    pub spelling: Spelling,
}

impl Node {
    fn implicit_folder(modified_ms: u64) -> Node {
        Node {
            kind: NodeKind::Folder,
            size: None,
            modified_ms,
            encrypted: false,
            spelling: Spelling::AsShown,
        }
    }
}

#[derive(Debug, Default)]
pub(crate) struct Index {
    pub format: String,
    pub skipped: usize,
    pub encrypted: bool,
    pub tool: Option<Tool>,
    folders: HashMap<String, BTreeMap<String, Node>>,
}

fn raw_name(value: &Value) -> Option<Vec<u8>> {
    path_from_wire(value).map(|path| path.into_os_string().into_vec())
}

impl Index {
    #[must_use]
    pub(crate) fn new(format: &str) -> Index {
        let mut index = Index {
            format: format.to_string(),
            ..Index::default()
        };
        index.folders.insert(String::new(), BTreeMap::new());
        index
    }

    pub(crate) fn add_all(&mut self, entries: &[Value]) {
        let legacy = Legacy::for_format(&self.format);
        for entry in entries {
            let Some(raw) = raw_name(&entry[0]) else {
                self.skipped += 1;
                continue;
            };
            match shown_path(&raw, legacy) {
                Some(shown) if shown.is_empty() => {}
                Some(shown) => {
                    let mut node = node_of(entry);
                    node.spelling = spelling_of(&raw, &shown);
                    self.add(&shown, node);
                }
                None => self.skipped += 1,
            }
        }
    }

    fn add(&mut self, shown: &str, node: Node) {
        if !self.make_folders_up_to(shown, node.modified_ms) {
            self.skipped += 1;
            return;
        }
        self.encrypted |= node.encrypted;
        let (parent, name) = parent_and_name(shown);
        let Some(siblings) = self.folders.get_mut(parent) else {
            self.skipped += 1;
            return;
        };
        match siblings.get(name).map(|old| old.kind) {
            Some(NodeKind::Folder) if node.kind != NodeKind::Folder => {
                self.skipped += 1;
                return;
            }
            Some(NodeKind::Folder) | None => {}
            Some(_) => self.skipped += 1,
        }
        let is_folder = node.kind == NodeKind::Folder;
        let spelling = siblings
            .get(name)
            .map_or(node.spelling, |old| old.spelling.max(node.spelling));
        siblings.insert(name.to_string(), Node { spelling, ..node });
        if is_folder {
            self.folders.entry(shown.to_string()).or_default();
        }
    }

    fn make_folders_up_to(&mut self, shown: &str, modified_ms: u64) -> bool {
        if self.folders.contains_key(parent_and_name(shown).0) {
            return true;
        }
        let mut at = 0;
        while let Some(slash) = shown[at..].find('/') {
            let folder = &shown[..at + slash];
            let (parent, name) = parent_and_name(folder);
            let siblings = self.folders.entry(parent.to_string()).or_default();
            match siblings.get(name).map(|node| node.kind) {
                Some(NodeKind::Folder) => {}
                Some(_) => return false,
                None => {
                    siblings.insert(name.to_string(), Node::implicit_folder(modified_ms));
                    self.folders.entry(folder.to_string()).or_default();
                }
            }
            at += slash + 1;
        }
        true
    }

    #[must_use]
    pub(crate) fn node(&self, inner: &str) -> Option<&Node> {
        let (parent, name) = parent_and_name(inner);
        self.folders.get(parent)?.get(name)
    }

    #[must_use]
    pub(crate) fn spelling_under(&self, inner: &str) -> Option<Spelling> {
        let own = self.node(inner)?.spelling;
        let below = self
            .folders
            .iter()
            .filter(|(parent, _)| is_within(parent, inner))
            .flat_map(|(_, children)| children.values())
            .map(|node| node.spelling)
            .max();
        Some(below.map_or(own, |below| below.max(own)))
    }

    #[must_use]
    pub(crate) fn smallest_encrypted(&self) -> Option<String> {
        self.folders
            .iter()
            .flat_map(|(parent, children)| {
                children
                    .iter()
                    .map(move |(name, node)| (parent, name, node))
            })
            .filter(|(_, _, node)| node.encrypted && node.kind == NodeKind::File)
            .min_by_key(|(_, _, node)| node.size.unwrap_or(u64::MAX))
            .map(|(parent, name, _)| {
                if parent.is_empty() {
                    name.clone()
                } else {
                    format!("{parent}/{name}")
                }
            })
    }

    #[cfg(test)]
    #[must_use]
    pub(crate) fn is_folder(&self, inner: &str) -> bool {
        self.folders.contains_key(inner)
    }

    #[must_use]
    pub(in crate::modules::files) fn listing(&self, inner: &str, mime: &MimeDb) -> Option<Listing> {
        let children = self.folders.get(inner)?;
        let mut listing = Listing::default();
        for (name, node) in children {
            listing
                .entries
                .insert(OsString::from(name), entry_of(name, node, mime));
        }
        Some(listing)
    }
}

fn node_of(entry: &Value) -> Node {
    let kind = match entry[1].as_str() {
        Some("file") => NodeKind::File,
        Some("folder") => NodeKind::Folder,
        Some("link") => NodeKind::Link,
        _ => NodeKind::Other,
    };
    Node {
        kind,
        size: entry[2].as_u64().filter(|_| kind != NodeKind::Folder),
        modified_ms: entry[3].as_u64().unwrap_or(0),
        encrypted: entry[4].as_bool().unwrap_or(false),
        spelling: Spelling::AsShown,
    }
}

fn entry_of(name: &str, node: &Node, mime: &MimeDb) -> Entry {
    let shown_mime = match node.kind {
        NodeKind::Folder => mime::FOLDER,
        _ => mime.by_name(name),
    };
    let kind = mime.kind(shown_mime);
    Entry {
        file_name: OsString::from(name),
        name: name.to_string(),
        kind,
        mime: shown_mime.to_string(),
        size: node.size.or((node.kind != NodeKind::Folder).then_some(0)),
        modified: UNIX_EPOCH + Duration::from_millis(node.modified_ms),
        link: node.kind == NodeKind::Link,
        broken: false,
        thumb: None,
        contents: if node.kind == NodeKind::File && mime.is_textual(shown_mime) {
            Contents::Text
        } else {
            Contents::Other
        },
    }
}
