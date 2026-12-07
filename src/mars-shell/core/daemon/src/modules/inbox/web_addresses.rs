use std::fmt::Write;
use std::sync::LazyLock;

use regex::Regex;

use super::look;
use crate::util::py;

const SCHEME: &str = "https://";
const ESCAPED_AMPERSAND: &str = "&amp;";
const WEB_LABEL: &str = "www";
const LONGEST_LABEL: usize = 63;
const LONGEST_HOST: usize = 253;
const LONGEST_PORT: usize = 5;
const LONGEST_ENTITY: usize = 10;
const SUBDOMAIN_LABELS: usize = 3;
const SHORTEST_OWNER: usize = 2;
const SHORTEST_SUBDOMAIN_OWNER: usize = 4;
const UNLINKED_ELEMENTS: [&str; 2] = ["a", "code"];
const PATH_STARTS: [char; 3] = ['/', '?', '#'];
const JOINERS: &str = ".@-=+&%$\\/~*`|^#:";
const CALL_OPENER: char = '(';
const REGISTRY_LEVELS: [&str; 7] = ["ac", "co", "com", "edu", "gov", "net", "org"];

const STANDALONE_ENDINGS: [&str; 5] = ["com", "edu", "gov", "io", "org"];
const SUBDOMAIN_ENDINGS: [&str; 239] = [
    "ac", "ad", "ae", "af", "ag", "ai", "al", "am", "ao", "app", "aq", "ar", "as", "at", "au",
    "aw", "ax", "az", "ba", "bb", "bd", "be", "bf", "bg", "bh", "bi", "biz", "bj", "blog", "bm",
    "bn", "bo", "br", "bs", "bt", "bw", "by", "bz", "ca", "cd", "cf", "cg", "ch", "ci", "ck", "cl",
    "cloud", "cm", "cn", "co", "cr", "cu", "cv", "cw", "cx", "cy", "cz", "de", "dev", "dj", "dk",
    "dm", "do", "dz", "ec", "ee", "eg", "es", "et", "eu", "fi", "fj", "fk", "fm", "fo", "fr", "ga",
    "ge", "gf", "gg", "gh", "gi", "gl", "gm", "gn", "gp", "gq", "gr", "gs", "gt", "gu", "gw", "gy",
    "hk", "hm", "hn", "hr", "ht", "hu", "ie", "il", "im", "info", "int", "iq", "ir", "is", "it",
    "je", "jm", "jo", "jp", "ke", "kg", "kh", "ki", "km", "kn", "kr", "kw", "ky", "kz", "la", "lb",
    "lc", "li", "lk", "lr", "ls", "lt", "lu", "lv", "ly", "ma", "mc", "me", "mg", "mh", "mil",
    "mm", "mn", "mo", "mp", "mq", "mr", "mt", "mu", "mv", "mw", "mx", "my", "mz", "na", "nc", "ne",
    "net", "nf", "ng", "ni", "nl", "no", "np", "nr", "nu", "nz", "om", "online", "pa", "pe", "pf",
    "pg", "ph", "pn", "pr", "pw", "qa", "re", "ro", "ru", "rw", "sa", "sb", "sd", "se", "sg",
    "shop", "si", "site", "sk", "sl", "sm", "sn", "sr", "ss", "st", "store", "su", "sv", "sx",
    "sy", "sz", "tc", "td", "tech", "tg", "th", "tj", "tk", "tl", "tm", "tn", "to", "tr", "tt",
    "tv", "tw", "tz", "ua", "ug", "uk", "us", "uy", "uz", "va", "vc", "ve", "vg", "vi", "vn", "vu",
    "wf", "wiki", "ws", "xyz", "ye", "yt", "za", "zm", "zw",
];
const CODE_ENDINGS: [&str; 19] = [
    "cc", "gd", "id", "in", "md", "mk", "ml", "ms", "pk", "pl", "pm", "ps", "pt", "py", "rs", "sc",
    "sh", "so", "tf",
];

static COMBINING_MARK: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"\A\p{M}").expect("the combining mark pattern is valid"));

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum Ending {
    Standalone,
    NeedsSubdomain,
    Code,
}

#[derive(Clone, Copy)]
struct ScannedPath {
    stop: usize,
    end: usize,
    ends_cleanly: bool,
}

enum Token<'made> {
    Tag(&'made str),
    Text { raw: &'made str, read: char },
}

impl<'made> Token<'made> {
    fn at(rest: &'made str) -> Option<Token<'made>> {
        let first = rest.chars().next()?;
        if first == '<'
            && let Some(end) = rest.find('>')
        {
            return Some(Token::Tag(&rest[..=end]));
        }
        if first == '&'
            && let Some(end) = rest
                .bytes()
                .take(LONGEST_ENTITY + 1)
                .position(|b| b == b';')
            && let Some(read) = entity_char(&rest[1..end])
        {
            return Some(Token::Text {
                raw: &rest[..=end],
                read,
            });
        }
        Some(Token::Text {
            raw: &rest[..first.len_utf8()],
            read: first,
        })
    }

    fn raw(&self) -> &'made str {
        match self {
            Token::Tag(raw) | Token::Text { raw, .. } => raw,
        }
    }
}

fn entity_char(name: &str) -> Option<char> {
    match name {
        "amp" => Some('&'),
        "lt" => Some('<'),
        "gt" => Some('>'),
        "quot" => Some('"'),
        "apos" => Some('\''),
        _ => {
            let hex = name.strip_prefix("#x")?;
            u32::from_str_radix(hex, 16).ok().and_then(char::from_u32)
        }
    }
}

#[must_use]
pub(super) fn with_addresses_linked(made: &str) -> String {
    let mut out = String::with_capacity(made.len());
    let mut unlinked_inside: Option<&'static str> = None;
    let mut before: Option<char> = None;
    let mut last_path: Option<ScannedPath> = None;
    let mut at = 0;
    while let Some(token) = Token::at(&made[at..]) {
        if unlinked_inside.is_none()
            && opens_address(before)
            && let Some(end) = address_end(made, at, &mut last_path)
        {
            let address = &made[at..end];
            write!(out, "<a href=\"{SCHEME}{address}\">{address}</a>")
                .expect("writing to a String can't fail");
            before = address.chars().next_back();
            at = end;
            continue;
        }
        match token {
            Token::Tag(tag) => unlinked_inside = unlinked_after(tag, unlinked_inside),
            Token::Text { read, .. } => before = Some(read),
        }
        out.push_str(token.raw());
        at += token.raw().len();
    }
    out
}

fn unlinked_after(tag: &str, inside: Option<&'static str>) -> Option<&'static str> {
    let name = tag.trim_start_matches('<').trim_end_matches('>');
    if let Some(closing) = name.strip_prefix('/') {
        return inside.filter(|&element| element != closing);
    }
    let element = name.split(' ').next().unwrap_or(name);
    inside.or_else(|| UNLINKED_ELEMENTS.into_iter().find(|&e| e == element))
}

fn joins(c: char) -> bool {
    look::word(c) || JOINERS.contains(c) || COMBINING_MARK.is_match(c.encode_utf8(&mut [0; 4]))
}

fn opens_address(before: Option<char>) -> bool {
    before.is_none_or(|c| !joins(c))
}

fn address_end(made: &str, at: usize, last_path: &mut Option<ScannedPath>) -> Option<usize> {
    let rest = &made[at..];
    let host = host_at(rest)?;
    let labels: Vec<&str> = host.split('.').collect();
    let ending = ending_of(&labels)?;
    let after_host = at + host.len() + port_length(&rest[host.len()..]);
    let (end, clean) = if made[after_host..].starts_with(PATH_STARTS) {
        let path = match *last_path {
            Some(path) if after_host < path.stop => path,
            _ => *last_path.insert(ScannedPath::at(made, after_host)),
        };
        (path.end, path.ends_cleanly)
    } else {
        (after_host, ends_cleanly(&made[after_host..]))
    };
    let has_path = made[after_host..end].starts_with('/');
    let stands_alone = has_path
        || under_a_registry(&labels)
        || on_the_web(&labels)
        || named_enough(ending, &labels);
    (stands_alone && clean).then_some(end)
}

fn host_at(rest: &str) -> Option<&str> {
    if !rest.starts_with(|c: char| c.is_ascii_alphanumeric()) {
        return None;
    }
    let run = rest
        .bytes()
        .take_while(|&b| b.is_ascii_alphanumeric() || b == b'-' || b == b'.')
        .count();
    let host = rest[..run].trim_end_matches('.');
    (host.contains('.') && host.len() <= LONGEST_HOST).then_some(host)
}

fn ending_of(labels: &[&str]) -> Option<Ending> {
    let &ending = labels.last()?;
    let owner = owner(labels)?;
    let well_formed = labels.iter().all(|label| {
        (1..=LONGEST_LABEL).contains(&label.len())
            && !label.starts_with('-')
            && !label.ends_with('-')
    });
    if !well_formed || !owner.bytes().any(|b| b.is_ascii_alphabetic()) {
        return None;
    }
    let listed = |endings: &[&str]| endings.binary_search(&ending).is_ok();
    if listed(&STANDALONE_ENDINGS) {
        Some(Ending::Standalone)
    } else if listed(&SUBDOMAIN_ENDINGS) {
        Some(Ending::NeedsSubdomain)
    } else if listed(&CODE_ENDINGS) {
        Some(Ending::Code)
    } else {
        None
    }
}

fn owner<'made>(labels: &[&'made str]) -> Option<&'made str> {
    labels.iter().rev().nth(1).copied()
}

fn named_enough(ending: Ending, labels: &[&str]) -> bool {
    let owner_length = owner(labels).map_or(0, str::len);
    match ending {
        Ending::Standalone => owner_length >= SHORTEST_OWNER,
        Ending::NeedsSubdomain => {
            labels.len() == SUBDOMAIN_LABELS && owner_length >= SHORTEST_SUBDOMAIN_OWNER
        }
        Ending::Code => false,
    }
}

fn under_a_registry(labels: &[&str]) -> bool {
    labels.len() >= SUBDOMAIN_LABELS
        && owner(labels).is_some_and(|level| REGISTRY_LEVELS.contains(&level))
}

fn on_the_web(labels: &[&str]) -> bool {
    labels.len() >= SUBDOMAIN_LABELS
        && labels
            .first()
            .is_some_and(|first| first.eq_ignore_ascii_case(WEB_LABEL))
}

fn port_length(rest: &str) -> usize {
    let Some(after_colon) = rest.strip_prefix(':') else {
        return 0;
    };
    let digits = after_colon.bytes().take_while(u8::is_ascii_digit).count();
    let joined = after_colon[digits..].chars().next().is_some_and(look::word);
    if (1..=LONGEST_PORT).contains(&digits) && !joined {
        1 + digits
    } else {
        0
    }
}

impl ScannedPath {
    fn at(made: &str, from: usize) -> ScannedPath {
        let mut stop = from;
        while let Some(Token::Text { raw, read }) = Token::at(&made[stop..]) {
            let one_char = raw.len() == read.len_utf8();
            if !(raw == ESCAPED_AMPERSAND || one_char && read != '<' && !py::space(read)) {
                break;
            }
            stop += raw.len();
        }
        let mut path = &made[from..stop];
        while !path.ends_with(ESCAPED_AMPERSAND)
            && let Some(trimmed) = path.strip_suffix(|c: char| look::LINK_ENDS_BEFORE.contains(c))
        {
            path = trimmed;
        }
        let end = from + path.len();
        ScannedPath {
            stop,
            end,
            ends_cleanly: ends_cleanly(&made[end..]),
        }
    }
}

fn ends_cleanly(rest: &str) -> bool {
    let mut at = 0;
    while let Some(Token::Text { raw, read }) = Token::at(&rest[at..]) {
        if !look::LINK_ENDS_BEFORE.contains(read) {
            return !joins(read) && read != CALL_OPENER;
        }
        at += raw.len();
    }
    true
}

#[cfg(test)]
mod tests {
    use super::super::markup::{escape, markup};
    use super::*;

    fn linked(text: &str) -> String {
        with_addresses_linked(&escape(text))
    }

    fn link(address: &str) -> String {
        format!("<a href=\"https://{address}\">{address}</a>")
    }

    #[test]
    fn the_endings_are_lower_case_sorted_and_apart() {
        for endings in [
            &STANDALONE_ENDINGS[..],
            &SUBDOMAIN_ENDINGS[..],
            &CODE_ENDINGS[..],
        ] {
            assert!(endings.is_sorted());
            assert!(endings.iter().all(|e| *e == e.to_ascii_lowercase()));
        }
        let elsewhere = |e: &&str| SUBDOMAIN_ENDINGS.contains(e) || CODE_ENDINGS.contains(e);
        assert!(!STANDALONE_ENDINGS.iter().any(elsewhere));
        assert!(!SUBDOMAIN_ENDINGS.iter().any(|e| CODE_ENDINGS.contains(e)));
    }

    #[test]
    fn a_bare_address_is_linked_without_what_ends_its_sentence() {
        let cases = [
            ("n.alicedoe.me", link("n.alicedoe.me")),
            ("see example.com.", format!("see {}.", link("example.com"))),
            ("(example.com)", format!("({})", link("example.com"))),
            ("“example.com”!", format!("“{}”!", link("example.com"))),
            ("example.com😀", format!("{}😀", link("example.com"))),
            (
                "x.com/a?b=1&c=2, ok",
                format!("{}, ok", link("x.com/a?b=1&amp;c=2")),
            ),
            ("t.me/somebody", link("t.me/somebody")),
            ("“x.com/a”", format!("“{}”", link("x.com/a"))),
            ("x.com/a…", format!("{}…", link("x.com/a"))),
            ("ok.so?(x.com/a b", format!("ok.so?({} b", link("x.com/a"))),
            ("my-site.co.uk:8080/x", link("my-site.co.uk:8080/x")),
            (
                "\"example.com\"",
                format!("&quot;{}&quot;", link("example.com")),
            ),
        ];
        for (text, expected) in cases {
            assert_eq!(linked(text), expected, "{text}");
        }
    }

    #[test]
    fn a_name_with_a_path_registry_or_web_label_is_linked_whatever_its_ending() {
        for text in [
            "docs.rs/serde",
            "notion.so/page",
            "irctc.co.in",
            "bbc.co.uk",
            "www.example.so",
            "blog.example.me",
            "alicedoe.me/notes",
            "mail.google.de",
            "tokopedia.co.id",
            "daraz.com.pk",
            "socket.io",
        ] {
            assert_eq!(linked(text), link(text), "{text}");
        }
    }

    #[test]
    fn a_name_that_reads_as_words_code_or_a_file_stays_words() {
        for text in [
            "README.md",
            "main.rs:42",
            "setup.py?",
            "config.h.in",
            "notion.so",
            "ok.so",
            "tell.me",
            "thik.hu",
            "abhi.kr",
            "self.app",
            "look.at",
            "x.com",
            "b.com",
            "B.COM",
            "ASP.NET",
            "COMMAND.COM",
            "London.UK",
            "Gen.AI",
            "LG.TV",
            "EXAMPLE.COM",
            "sorry.im late",
            "pls.dm me",
            "send.ss",
            "nice.gg",
            "bro.fr",
            "the.PR",
            "self.net",
            "np.int",
            "torch.mm",
            "env.dev",
            "duration.ms",
            "hh.mm.ss",
            "logo.ai",
            "configure.ac",
            "main.mm",
            "Code.gs",
            "messages.mo",
            "top.sv",
            "kernel.cl",
            "data.nc",
            "water.xyz",
            "emacs.info",
            "just.do.it",
            "works.for.me",
            "let.it.be",
            "sounds.good.to.me",
            "you.are.good.at",
            "(df.info)",
            "print(self.user.id)",
            "event.target.id",
            "request.user.pk",
            "event.time.ms",
        ] {
            assert_eq!(linked(text), escape(text), "{text}");
        }
    }

    #[test]
    fn what_only_looks_like_an_address_stays_words() {
        for text in [
            "done.Now we go",
            "bob@example.com",
            "src/main.rs",
            "~/notes.com",
            "e.g. this, i.e. that",
            "v1.2.3 and 3.5.in",
            "foo_bar.com",
            "df.info()",
            "AT&T.com",
            "example.com's page",
            "veo.co\u{301}mo",
            "x.com-ish",
            "#tag.com",
            "a..com",
            "-x.com",
            "mailto:x.com",
            "example.com:42:10",
            "example.com.au1",
        ] {
            assert_eq!(linked(text), escape(text), "{text}");
        }
    }

    #[test]
    fn a_path_is_scanned_once_however_many_addresses_start_inside_it() {
        let crafted = format!("a.io/{}\"x", "(b.io/".repeat(20_000));
        let started = std::time::Instant::now();
        assert_eq!(linked(&crafted), escape(&crafted));
        assert!(started.elapsed() < std::time::Duration::from_secs(1));
        let closers = format!("a.io/{}{}\"x", "(b.io/".repeat(20_000), ")".repeat(20_000));
        assert_eq!(linked(&closers), escape(&closers));
    }

    #[test]
    fn marks_wrap_the_link_and_code_or_a_mention_keeps_its_words() {
        assert_eq!(
            markup("*example.com* and _x.com/ab_", &[]),
            format!(
                "<b>{}</b> and <i>{}</i>",
                link("example.com"),
                link("x.com/ab")
            )
        );
        assert_eq!(
            markup("`example.com`", &[]),
            "<code>&#x2009;example.com&#x2009;</code>"
        );
        assert_eq!(
            markup("```\nexample.com\n``` then x.com/a", &[]),
            format!("<code>example.com</code> then {}", link("x.com/a"))
        );
        assert_eq!(
            markup("@bob.com hi", &["bob.com".to_string()]),
            "<a href=\"mention:0\"><b>@bob.com</b></a> hi"
        );
        assert_eq!(
            markup("https://example.com/a and example.org", &[]),
            "<a href=\"https://example.com/a\">https://example.com/a</a> and \
             <a href=\"https://example.org\">example.org</a>"
        );
    }
}
