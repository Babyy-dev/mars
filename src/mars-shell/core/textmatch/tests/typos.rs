use mars_textmatch::Letters;
use mars_textmatch::Text;
use mars_textmatch::Typos;
use mars_textmatch::best;
use mars_textmatch::text_score;

fn forgiving(word: &str, name: &str) -> Option<f64> {
    text_score(word, &Text::new(name), Letters::Adjacent, Typos::Forgiven)
}

fn best_forgiving(typed: &[&str], names: &[&str]) -> Option<f64> {
    let words: Vec<String> = typed.iter().map(ToString::to_string).collect();
    let fields: Vec<(Text, f64)> = names.iter().map(|name| (Text::new(name), 1.0)).collect();
    best(&words, &fields, Letters::Adjacent, Typos::Forgiven)
}

#[test]
fn one_missing_letter_still_finds_the_name() {
    assert!(forgiving("firfox", "Firefox").is_some());
}

#[test]
fn two_swapped_letters_count_as_one_typo() {
    assert!(forgiving("fierfox", "Firefox").is_some());
}

#[test]
fn a_typo_in_an_unfinished_word_still_finds_the_name() {
    assert!(forgiving("fierf", "Firefox").is_some());
}

#[test]
fn a_typo_is_forgiven_in_any_word_of_the_name() {
    assert!(forgiving("studoi", "Visual Studio Code").is_some());
}

#[test]
fn words_under_four_letters_must_be_spelled_right() {
    assert_eq!(forgiving("fre", "Fire"), None);
}

#[test]
fn words_under_eight_letters_get_one_typo_not_two() {
    assert_eq!(forgiving("fxrfox", "Firefox"), None);
}

#[test]
fn words_of_eight_letters_or_more_get_two_typos() {
    assert!(forgiving("thnderbrid", "Thunderbird").is_some());
}

#[test]
fn the_first_letter_must_be_right() {
    assert_eq!(forgiving("girefox", "Firefox"), None);
}

#[test]
fn letters_count_as_letters_not_bytes() {
    assert!(forgiving("müncen", "München").is_some());
}

#[test]
fn typos_are_refused_unless_asked_for() {
    let name = Text::new("Firefox");
    let refused = text_score("firfox", &name, Letters::Adjacent, Typos::Refused);
    assert_eq!(refused, None);
}

#[test]
fn a_word_spelled_right_scores_the_same_with_typos_forgiven() {
    let name = Text::new("Visual Studio Code");
    for typed in ["visual studio code", "vis", "studio", "vsc", "dio"] {
        assert_eq!(
            text_score(typed, &name, Letters::Adjacent, Typos::Forgiven),
            text_score(typed, &name, Letters::Adjacent, Typos::Refused),
            "{typed}"
        );
    }
}

#[test]
fn a_typo_scores_below_scattered_letters() {
    let name = Text::new("Firefox");
    let typo = text_score("firfox", &name, Letters::Adjacent, Typos::Forgiven);
    let scattered = text_score("frfx", &name, Letters::MayScatter, Typos::Refused);
    let (Some(typo), Some(scattered)) = (typo, scattered) else {
        panic!("both match: {typo:?} {scattered:?}");
    };
    assert!(typo < scattered);
}

#[test]
fn typos_are_forgiven_only_in_the_first_field() {
    let firefox = ["Firefox", "Web Browser"];
    assert!(best_forgiving(&["firfox"], &firefox).is_some());
    assert_eq!(best_forgiving(&["browsr"], &firefox), None);
}

#[test]
fn no_typed_words_match_nothing() {
    assert_eq!(best_forgiving(&[], &["Firefox"]), None);
}
