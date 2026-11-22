use std::collections::HashMap;
use std::io;
use std::os::fd::OwnedFd;
use std::path::{Component, Path, PathBuf};
use std::sync::Arc;
use std::time::Duration;

use thiserror::Error;
use tokio::io::AsyncReadExt;
use tokio::net::unix::pipe;
use tokio::sync::OnceCell;
use tokio::time;
use zbus::Connection;
use zbus::proxy::MethodFlags;
use zbus::zvariant::{Fd, Value};

use super::search::MOST_RESULTS;
use crate::util::{file_uri, name_owner, objmgr};

const SERVICE: &str = "org.freedesktop.LocalSearch3";
const ENDPOINT_PATH: &str = "/org/freedesktop/Tracker3/Endpoint";
const ENDPOINT_INTERFACE: &str = "org.freedesktop.Tracker3.Endpoint";
const LONGEST_QUERY: Duration = Duration::from_secs(2);
const ROOTS_QUERY: &str = "SELECT DISTINCT ?url WHERE { \
     ?folder a tracker:IndexedFolder ; tracker:available true ; nie:isStoredAs ?url }";
const NAMES_QUERY: &str = "SELECT DISTINCT ?file ?modified WHERE { \
     GRAPH tracker:FileSystem { ?file fts:match ~match ; nfo:fileLastModified ?modified } \
     FILTER(STRSTARTS(STR(?file), ~under)) } ORDER BY DESC(?modified) LIMIT ";
const INT_BYTES: usize = size_of::<i32>();

#[derive(Debug, Error)]
pub(super) enum IndexError {
    #[error("the index is not running")]
    Absent,
    #[error("the folder is outside the index")]
    Outside,
    #[error("no answer within {} s", LONGEST_QUERY.as_secs())]
    TimedOut,
    #[error("bad cursor: {0}")]
    Cursor(&'static str),
    #[error(transparent)]
    Bus(#[from] zbus::Error),
    #[error(transparent)]
    Io(#[from] io::Error),
}

#[derive(Clone, Default)]
pub(super) struct SessionBus(Arc<OnceCell<Connection>>);

impl SessionBus {
    async fn connection(&self) -> zbus::Result<Connection> {
        self.0.get_or_try_init(Connection::session).await.cloned()
    }
}

pub(super) struct Index {
    connection: Connection,
}

impl Index {
    pub(super) async fn on_bus(bus: &SessionBus) -> Result<Index, IndexError> {
        let connection = bus.connection().await?;
        if name_owner::current(&connection, SERVICE).await.is_none() {
            return Err(IndexError::Absent);
        }
        Ok(Index { connection })
    }

    pub(super) async fn covers(&self, folder: &Path) -> Result<(), IndexError> {
        let roots = self.query(ROOTS_QUERY, HashMap::new()).await?;
        let covered = roots
            .iter()
            .filter_map(|row| file_uri::uri_path_buf(row.first()?))
            .any(|root| inside_unhidden(folder, &root));
        if covered {
            Ok(())
        } else {
            Err(IndexError::Outside)
        }
    }

    pub(super) async fn files_named(
        &self,
        under: &Path,
        text: &str,
    ) -> Result<Vec<PathBuf>, IndexError> {
        let mut prefix = file_uri::uri_of_path(under);
        if !prefix.ends_with('/') {
            prefix.push('/');
        }
        let arguments = HashMap::from([
            ("match", Value::from(fts_phrase(text))),
            ("under", Value::from(prefix)),
        ]);
        let sparql = format!("{NAMES_QUERY}{MOST_RESULTS}");
        let rows = self.query(&sparql, arguments).await?;
        Ok(rows
            .iter()
            .filter_map(|row| file_uri::uri_path_buf(row.first()?))
            .filter(|path| path.starts_with(under))
            .collect())
    }

    async fn query(
        &self,
        sparql: &str,
        arguments: HashMap<&str, Value<'_>>,
    ) -> Result<Vec<Vec<String>>, IndexError> {
        let proxy =
            objmgr::plain(&self.connection, SERVICE, ENDPOINT_PATH, ENDPOINT_INTERFACE).await?;
        let (reader, writer) = io::pipe()?;
        let mut cursor = pipe::Receiver::from_owned_fd(OwnedFd::from(reader))?;
        let answer = async {
            let writer = OwnedFd::from(writer);
            let body = (sparql, Fd::from(&writer), arguments);
            let names = proxy
                .call_with_flags::<_, _, Vec<String>>(
                    "Query",
                    MethodFlags::NoAutoStart.into(),
                    &body,
                )
                .await;
            drop(writer);
            names?;
            let mut bytes = Vec::new();
            cursor.read_to_end(&mut bytes).await?;
            parse_cursor(&bytes)
        };
        time::timeout(LONGEST_QUERY, answer)
            .await
            .map_err(|_| IndexError::TimedOut)?
    }
}

fn inside_unhidden(folder: &Path, root: &Path) -> bool {
    folder.strip_prefix(root).is_ok_and(|below| {
        below.components().all(|part| match part {
            Component::Normal(name) => !name.as_encoded_bytes().starts_with(b"."),
            _ => false,
        })
    })
}

#[must_use]
pub(super) fn fts_phrase(text: &str) -> String {
    format!("\"{}\"", text.replace('"', "\"\""))
}

fn int_at(bytes: &[u8], at: usize) -> Result<i32, IndexError> {
    bytes
        .get(at..at + INT_BYTES)
        .and_then(|raw| raw.try_into().ok())
        .map(i32::from_ne_bytes)
        .ok_or(IndexError::Cursor("cut short"))
}

fn count_at(bytes: &[u8], at: usize) -> Result<usize, IndexError> {
    usize::try_from(int_at(bytes, at)?).map_err(|_| IndexError::Cursor("negative number"))
}

pub(super) fn parse_cursor(bytes: &[u8]) -> Result<Vec<Vec<String>>, IndexError> {
    let mut rows = Vec::new();
    let mut at = 0;
    while at < bytes.len() {
        let columns = count_at(bytes, at)?;
        let offsets_at = at + INT_BYTES * (1 + columns);
        let data_at = offsets_at + INT_BYTES * columns;
        let mut row = Vec::with_capacity(columns);
        let mut start = 0;
        for column in 0..columns {
            let end = count_at(bytes, offsets_at + INT_BYTES * column)?;
            let text = bytes
                .get(data_at + start..data_at + end)
                .filter(|_| bytes.get(data_at + end) == Some(&0))
                .ok_or(IndexError::Cursor("bad offset"))?;
            row.push(String::from_utf8_lossy(text).into_owned());
            start = end + 1;
        }
        rows.push(row);
        at = data_at + start;
    }
    Ok(rows)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn recorded_row(columns: &[&str]) -> Vec<u8> {
        let mut bytes = Vec::new();
        let count = |n: usize| i32::try_from(n).unwrap().to_ne_bytes();
        bytes.extend(count(columns.len()));
        for _ in columns {
            bytes.extend(count(1));
        }
        let mut end = 0;
        for column in columns {
            end += column.len();
            bytes.extend(count(end));
            end += 1;
        }
        for column in columns {
            bytes.extend(column.as_bytes());
            bytes.push(0);
        }
        bytes
    }

    #[test]
    fn a_recorded_cursor_reads_back_row_by_row() {
        let mut bytes = recorded_row(&["file:///a/Chat%20Report.zip", "2026-04-04T17:54:02Z"]);
        bytes.extend(recorded_row(&["file:///a/b", ""]));
        let rows = parse_cursor(&bytes).unwrap();
        assert_eq!(
            rows,
            [
                vec!["file:///a/Chat%20Report.zip", "2026-04-04T17:54:02Z"],
                vec!["file:///a/b", ""],
            ]
        );
    }

    #[test]
    fn the_layout_matches_what_localsearch_wrote() {
        let mut bytes = Vec::new();
        for int in [2, 1, 5, 3, 6] {
            bytes.extend(i32::to_ne_bytes(int));
        }
        bytes.extend(b"abc\0de\0");
        assert_eq!(parse_cursor(&bytes).unwrap(), [vec!["abc", "de"]]);
    }

    #[test]
    fn a_cut_or_lying_cursor_is_an_error() {
        let whole = recorded_row(&["abc", "de"]);
        assert!(parse_cursor(&whole[..whole.len() - 1]).is_err());
        assert!(parse_cursor(&whole[..3]).is_err());
        let mut lying = whole;
        lying[12..16].copy_from_slice(&i32::to_ne_bytes(400));
        assert!(parse_cursor(&lying).is_err());
        lying[12..16].copy_from_slice(&i32::to_ne_bytes(-1));
        assert!(parse_cursor(&lying).is_err());
        assert!(parse_cursor(&[]).unwrap().is_empty());
    }

    #[test]
    fn the_text_is_one_quoted_phrase() {
        assert_eq!(fts_phrase("report"), "\"report\"");
        assert_eq!(fts_phrase("a \"b\" OR c*"), "\"a \"\"b\"\" OR c*\"");
        assert_eq!(fts_phrase("back\\slash'"), "\"back\\slash'\"");
        assert_eq!(fts_phrase("\""), "\"\"\"\"");
    }

    #[test]
    fn hidden_folders_below_a_root_are_outside() {
        let root = Path::new("/home/u/Documents");
        assert!(inside_unhidden(Path::new("/home/u/Documents"), root));
        assert!(inside_unhidden(Path::new("/home/u/Documents/a b"), root));
        assert!(!inside_unhidden(
            Path::new("/home/u/Documents/.git/x"),
            root
        ));
        assert!(!inside_unhidden(Path::new("/home/u/Documentsx"), root));
        assert!(!inside_unhidden(Path::new("/home/u"), root));
    }

    const ANY_FILES_QUERY: &str =
        "SELECT ?file WHERE { GRAPH tracker:FileSystem { ?file a nfo:FileDataObject } } LIMIT 100";

    fn first_word(path: &Path) -> Option<String> {
        let name = path.file_stem()?.to_str()?;
        name.split(|c: char| !c.is_ascii_alphabetic())
            .find(|word| word.len() >= 3)
            .map(str::to_string)
    }

    #[tokio::test]
    async fn the_running_index_finds_names_without_breaking_on_quotes() {
        let Ok(index) = Index::on_bus(&SessionBus::default()).await else {
            return;
        };
        let roots: Vec<PathBuf> = index
            .query(ROOTS_QUERY, HashMap::new())
            .await
            .unwrap()
            .iter()
            .map(|row| {
                let path = file_uri::uri_path_buf(&row[0]).unwrap();
                assert_eq!(file_uri::uri_of_path(&path), row[0]);
                path
            })
            .collect();
        let files = index.query(ANY_FILES_QUERY, HashMap::new()).await.unwrap();
        let known = files.iter().find_map(|row| {
            let path = file_uri::uri_path_buf(&row[0])?;
            let root = roots.iter().find(|root| {
                path.parent()
                    .is_some_and(|folder| inside_unhidden(folder, root))
            })?;
            Some((root.clone(), first_word(&path)?, path))
        });
        let Some((root, word, path)) = known else {
            return;
        };
        index.covers(&root).await.unwrap();
        let found = index.files_named(&root, &word).await.unwrap();
        assert!(found.contains(&path) || found.len() == MOST_RESULTS);
        for text in [
            "\"",
            "\\",
            "\") } SELECT ?x { ?x ?p ?o",
            "' OR 1",
            "NEAR(a b)",
        ] {
            let found = index.files_named(&root, text).await.unwrap();
            assert!(found.iter().all(|path| path.starts_with(&root)));
        }
    }
}
