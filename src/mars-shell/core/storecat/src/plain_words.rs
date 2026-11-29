use std::mem;

const PROPRIETARY: &str = "LicenseRef-proprietary";
const LICENCE_REF_PREFIX: &str = "LicenseRef-";

#[must_use]
pub fn sentence_case(id: &str) -> String {
    let mut sentence = String::new();
    for (position, word) in words_of(id).iter().enumerate() {
        if position > 0 {
            sentence.push(' ');
        }
        if is_acronym(word) {
            sentence.push_str(word);
        } else if position == 0 {
            let mut letters = word.chars();
            sentence.extend(letters.next().into_iter().flat_map(char::to_uppercase));
            sentence.push_str(&letters.as_str().to_lowercase());
        } else {
            sentence.push_str(&word.to_lowercase());
        }
    }
    sentence
}

fn words_of(id: &str) -> Vec<String> {
    let letters: Vec<char> = id.chars().collect();
    let mut words = Vec::new();
    let mut word = String::new();
    for (at, &letter) in letters.iter().enumerate() {
        if matches!(letter, '-' | '_' | ' ') {
            if !word.is_empty() {
                words.push(mem::take(&mut word));
            }
            continue;
        }
        let previous = at
            .checked_sub(1)
            .and_then(|before| letters.get(before))
            .copied();
        let next = letters.get(at + 1).copied();
        if !word.is_empty() && starts_word(previous, letter, next) {
            words.push(mem::take(&mut word));
        }
        word.push(letter);
    }
    if !word.is_empty() {
        words.push(word);
    }
    words
}

fn starts_word(previous: Option<char>, letter: char, next: Option<char>) -> bool {
    if !letter.is_uppercase() {
        return false;
    }
    let Some(previous) = previous else {
        return false;
    };
    let next_is_lowercase = next.is_some_and(char::is_lowercase);
    previous.is_lowercase()
        || ((previous.is_uppercase() || previous.is_ascii_digit()) && next_is_lowercase)
}

fn is_acronym(word: &str) -> bool {
    word.chars().count() > 1 && !word.chars().any(char::is_lowercase)
}

#[must_use]
pub fn plain_licence(spdx: &str) -> String {
    let terms: Vec<String> = spdx.split_whitespace().map(plain_term).collect();
    terms.join(" ")
}

fn plain_term(term: &str) -> String {
    let opened = term.trim_start_matches('(');
    let (opening, rest) = term.split_at(term.len() - opened.len());
    let (licence, closing) = rest.split_at(rest.trim_end_matches(')').len());
    format!("{opening}{}{closing}", plain_licence_id(licence))
}

fn plain_licence_id(id: &str) -> String {
    match id {
        "AND" => return "and".to_owned(),
        "OR" => return "or".to_owned(),
        "WITH" => return "with".to_owned(),
        _ => {}
    }
    if id.eq_ignore_ascii_case(PROPRIETARY) {
        return "Proprietary".to_owned();
    }
    if let Some(name) = id.strip_prefix(LICENCE_REF_PREFIX) {
        return sentence_case(name);
    }
    if let Some(base) = id
        .strip_suffix("-or-later")
        .or_else(|| id.strip_suffix('+'))
    {
        return format!("{} or later", spaced_version(base));
    }
    spaced_version(id.strip_suffix("-only").unwrap_or(id))
}

fn spaced_version(id: &str) -> String {
    let mut spaced = String::new();
    for (position, part) in id.split('-').enumerate() {
        if position > 0 {
            let is_version =
                part.starts_with(|letter: char| letter.is_ascii_digit()) && part.contains('.');
            spaced.push(if is_version { ' ' } else { '-' });
        }
        spaced.push_str(part);
    }
    spaced
}
