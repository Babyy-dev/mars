use thiserror::Error;

#[derive(Debug, Error)]
#[error("its %{field}% is missing or not valid")]
pub(crate) struct DamagedDesc {
    field: String,
}

pub(super) fn missing(field: &str) -> DamagedDesc {
    DamagedDesc {
        field: field.to_owned(),
    }
}

pub(super) struct Section<'desc> {
    pub(super) key: &'desc str,
    pub(super) value: &'desc str,
}

impl Section<'_> {
    pub(super) fn number(&self) -> Result<u64, DamagedDesc> {
        self.value.parse().map_err(|_| missing(self.key))
    }
}

pub(super) fn sections(desc: &str) -> Sections<'_> {
    Sections { rest: desc }
}

pub(super) struct Sections<'desc> {
    rest: &'desc str,
}

impl<'desc> Iterator for Sections<'desc> {
    type Item = Section<'desc>;

    fn next(&mut self) -> Option<Section<'desc>> {
        while !self.rest.is_empty() {
            let (line, after) = self.rest.split_once('\n').unwrap_or((self.rest, ""));
            self.rest = after;
            let Some(key) = line
                .strip_prefix('%')
                .and_then(|line| line.strip_suffix('%'))
            else {
                continue;
            };
            let (value, after) = self.rest.split_at(value_length(self.rest));
            self.rest = after;
            return Some(Section {
                key,
                value: value.trim_end_matches('\n'),
            });
        }
        None
    }
}

fn value_length(text: &str) -> usize {
    text.split_inclusive('\n')
        .take_while(|line| !line.trim_end().is_empty())
        .map(str::len)
        .sum()
}

#[derive(Clone, Copy, Default, Debug)]
pub(super) struct Span {
    start: usize,
    end: usize,
}

#[derive(Default)]
pub(super) struct TextPool {
    all: String,
}

impl TextPool {
    pub(super) fn keep(&mut self, value: &str) -> Span {
        let start = self.all.len();
        self.all.push_str(value);
        Span {
            start,
            end: self.all.len(),
        }
    }

    #[must_use]
    pub(super) fn text(&self, span: Span) -> &str {
        &self.all[span.start..span.end]
    }

    pub(super) fn shrink_to_fit(&mut self) {
        self.all.shrink_to_fit();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const ACL_DESC: &str = "%FILENAME%\nacl-2.4.0-1-x86_64.pkg.tar.zst\n\n%NAME%\nacl\n\n\
        %VERSION%\n2.4.0-1\n\n%CSIZE%\n150821\n\n%PROVIDES%\nlibacl.so=1-64\n\n\
        %DEPENDS%\nglibc\nattr\n\n%EMPTY%\n\n%BUILDDATE%\n1782738989\n";

    fn section<'desc>(desc: &'desc str, key: &str) -> Option<Section<'desc>> {
        sections(desc).find(|section| section.key == key)
    }

    #[test]
    fn reads_single_and_list_values() {
        assert_eq!(section(ACL_DESC, "NAME").map(|s| s.value), Some("acl"));
        assert_eq!(
            section(ACL_DESC, "VERSION").map(|s| s.value),
            Some("2.4.0-1")
        );
        let depends: Vec<&str> = section(ACL_DESC, "DEPENDS")
            .unwrap()
            .value
            .lines()
            .collect();
        assert_eq!(depends, ["glibc", "attr"]);
    }

    #[test]
    fn an_empty_section_does_not_swallow_the_next() {
        assert_eq!(section(ACL_DESC, "EMPTY").map(|s| s.value), Some(""));
        assert_eq!(
            section(ACL_DESC, "BUILDDATE").map(|s| s.value),
            Some("1782738989")
        );
    }

    #[test]
    fn numbers_and_bad_numbers() {
        assert_eq!(
            section(ACL_DESC, "CSIZE").unwrap().number().unwrap(),
            150_821
        );
        assert!(section(ACL_DESC, "NAME").unwrap().number().is_err());
    }

    #[test]
    fn pool_gives_back_what_it_kept() {
        let mut pool = TextPool::default();
        let first = pool.keep("firefox");
        let second = pool.keep("libacl.so=1-64\nlibfoo");
        assert_eq!(pool.text(first), "firefox");
        assert_eq!(pool.text(second).lines().count(), 2);
    }
}
