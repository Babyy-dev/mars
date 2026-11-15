use std::io;
use std::path::Path;
use std::sync::OnceLock;

use regex::Regex;
use serde_json::{Value, json};

use super::store::{Pair, Table};

const SNIPPETS_HEADER: [&str; 2] = [
    "# mars-dictate snippets: a phrase <TAB> the text it puts in (\\n: a line break).",
    "# Say the phrase on its own. `mars-dictate snippets add PHRASE TEXT`, or edit here.",
];

pub(super) const FILE_NAME: &str = "snippets.tsv";

pub(super) fn phrase_key(phrase: &str) -> String {
    static WORD: OnceLock<Regex> = OnceLock::new();
    let word = WORD.get_or_init(|| Regex::new(r"[\w']+").expect("the word pattern is valid"));
    let lowercase = phrase.to_lowercase();
    word.find_iter(&lowercase)
        .map(|found| found.as_str())
        .collect::<Vec<_>>()
        .join(" ")
}

fn keyed(path: &Path) -> io::Result<Table> {
    Ok(Table::read(path)?.rekeyed(phrase_key))
}

pub(super) fn rows(dir: &Path) -> Vec<Value> {
    let Ok(table) = keyed(&dir.join(FILE_NAME)) else {
        return Vec::new();
    };
    let mut snippets: Vec<Pair> = table
        .pairs
        .into_iter()
        .filter(|pair| !pair.key.is_empty())
        .collect();
    snippets.sort();
    snippets
        .into_iter()
        .map(|snippet| json!({"id": snippet.key, "text": snippet.value.replace("\\n", "\n")}))
        .collect()
}

pub(super) fn add(dir: &Path, phrase: &str, text: &str) -> io::Result<()> {
    let path = dir.join(FILE_NAME);
    let mut table = keyed(&path)?;
    table.set(&phrase_key(phrase), &text.replace('\n', "\\n"));
    table.save(&path, &SNIPPETS_HEADER)
}

pub(super) fn forget(dir: &Path, phrase: &str) -> io::Result<bool> {
    let path = dir.join(FILE_NAME);
    let mut table = Table::read(&path)?;
    let key = phrase_key(phrase);
    let before = table.pairs.len();
    table.pairs.retain(|pair| phrase_key(&pair.key) != key);
    if table.pairs.len() == before {
        return Ok(false);
    }
    table.save(&path, &SNIPPETS_HEADER)?;
    Ok(true)
}
