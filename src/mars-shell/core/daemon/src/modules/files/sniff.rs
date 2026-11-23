use std::fs;
use std::path::PathBuf;

const MAGIC_HEADER: &[u8] = b"MIME-Magic\0\n";

struct Matchlet {
    indent: usize,
    offset: usize,
    range: usize,
    value: Vec<u8>,
    mask: Option<Vec<u8>>,
}

impl Matchlet {
    fn hits(&self, head: &[u8]) -> bool {
        (self.offset..self.offset + self.range).any(|at| {
            head.get(at..at + self.value.len()).is_some_and(|window| {
                window
                    .iter()
                    .zip(&self.value)
                    .enumerate()
                    .all(|(index, (got, want))| {
                        let mask = self.mask.as_ref().map_or(0xff, |mask| mask[index]);
                        got & mask == want & mask
                    })
            })
        })
    }
}

struct Section<'magic> {
    priority: u32,
    mime: &'magic str,
    matchlets: Vec<Matchlet>,
}

impl Section<'_> {
    fn hits(&self, head: &[u8]) -> bool {
        (0..self.matchlets.len())
            .filter(|at| self.matchlets[*at].indent == 0)
            .any(|at| self.hits_from(at, head))
    }

    fn hits_from(&self, at: usize, head: &[u8]) -> bool {
        let parent = &self.matchlets[at];
        if !parent.hits(head) {
            return false;
        }
        let children: Vec<usize> = (at + 1..self.matchlets.len())
            .take_while(|child| self.matchlets[*child].indent > parent.indent)
            .filter(|child| self.matchlets[*child].indent == parent.indent + 1)
            .collect();
        children.is_empty() || children.iter().any(|child| self.hits_from(*child, head))
    }
}

struct Reader<'magic> {
    bytes: &'magic [u8],
    at: usize,
}

impl<'magic> Reader<'magic> {
    fn peek(&self) -> Option<u8> {
        self.bytes.get(self.at).copied()
    }

    fn take(&mut self, count: usize) -> Option<&'magic [u8]> {
        let taken = self.bytes.get(self.at..self.at + count)?;
        self.at += count;
        Some(taken)
    }

    fn until(&mut self, end: u8) -> Option<&'magic [u8]> {
        let length = self
            .bytes
            .get(self.at..)?
            .iter()
            .position(|byte| *byte == end)?;
        let taken = self.take(length)?;
        self.at += 1;
        Some(taken)
    }

    fn number_until(&mut self, end: u8) -> Option<usize> {
        let digits = self.until(end)?;
        if digits.is_empty() {
            return Some(0);
        }
        std::str::from_utf8(digits).ok()?.parse().ok()
    }

    fn number_after(&mut self, sign: u8) -> Option<usize> {
        if self.peek() != Some(sign) {
            return None;
        }
        self.at += 1;
        let start = self.at;
        while self.peek().is_some_and(|byte| byte.is_ascii_digit()) {
            self.at += 1;
        }
        std::str::from_utf8(&self.bytes[start..self.at])
            .ok()?
            .parse()
            .ok()
    }

    fn section(&mut self) -> Option<Section<'magic>> {
        if self.peek() != Some(b'[') {
            return None;
        }
        self.at += 1;
        let priority = self.number_until(b':')?;
        let mime = std::str::from_utf8(self.until(b']')?).ok()?;
        self.until(b'\n')?;
        let mut matchlets = Vec::new();
        while self.peek().is_some_and(|byte| byte != b'[') {
            matchlets.push(self.matchlet()?);
        }
        Some(Section {
            priority: u32::try_from(priority).ok()?,
            mime,
            matchlets,
        })
    }

    fn matchlet(&mut self) -> Option<Matchlet> {
        let indent = self.number_until(b'>')?;
        let offset = self.number_until(b'=')?;
        let length = usize::from(u16::from_be_bytes(self.take(2)?.try_into().ok()?));
        let mut value = self.take(length)?.to_vec();
        let mut mask = if self.peek() == Some(b'&') {
            self.at += 1;
            Some(self.take(length)?.to_vec())
        } else {
            None
        };
        let word = self.number_after(b'~').unwrap_or(1);
        let range = self.number_after(b'+').unwrap_or(1).max(1);
        self.until(b'\n')?;
        if word > 1 && cfg!(target_endian = "little") {
            for bytes in std::iter::once(&mut value).chain(mask.as_mut()) {
                bytes.chunks_mut(word).for_each(<[u8]>::reverse);
            }
        }
        Some(Matchlet {
            indent,
            offset,
            range,
            value,
            mask,
        })
    }
}

fn best_in(magic: &[u8], head: &[u8]) -> Option<(u32, String)> {
    let mut reader = Reader {
        bytes: magic.strip_prefix(MAGIC_HEADER)?,
        at: 0,
    };
    while let Some(section) = reader.section() {
        if section.hits(head) {
            return Some((section.priority, section.mime.to_string()));
        }
    }
    None
}

#[must_use]
pub(super) fn sniffed(folders: &[PathBuf], head: &[u8]) -> Option<String> {
    folders
        .iter()
        .filter_map(|folder| fs::read(folder.join("magic")).ok())
        .filter_map(|magic| best_in(&magic, head))
        .max_by_key(|(priority, _)| *priority)
        .map(|(_, mime)| mime)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn system() -> Vec<PathBuf> {
        vec![PathBuf::from("/usr/share/mime")]
    }

    #[test]
    fn contents_name_their_type() {
        let matroska = b"\x1aE\xdf\xa3\xa3B\x86\x81\x01B\xf7\x81\x01B\xf2\x81\x04B\xf3\x81\x08B\x82\x88matroska";
        assert_eq!(
            sniffed(&system(), matroska).as_deref(),
            Some("application/x-matroska")
        );
        assert_eq!(
            sniffed(&system(), b"%PDF-1.7\n").as_deref(),
            Some("application/pdf")
        );
        assert_eq!(
            sniffed(&system(), b"\x89PNG\r\n\x1a\n\0\0\0\rIHDR").as_deref(),
            Some("image/png")
        );
    }

    #[test]
    fn nothing_known_is_none() {
        assert_eq!(sniffed(&system(), b"\x01\x02\x03\x04 nothing"), None);
        assert_eq!(sniffed(&[], b"%PDF-1.7\n"), None);
    }

    #[test]
    fn indented_matchlets_need_their_parent() {
        let magic = b"MIME-Magic\0\n[50:a/b]\n>0=\0\x02AB\n1>4=\0\x01C\n";
        assert_eq!(
            best_in(magic, b"AB..C").map(|found| found.1).as_deref(),
            Some("a/b")
        );
        assert_eq!(best_in(magic, b"AB..D"), None);
        assert_eq!(best_in(magic, b"XB..C"), None);
    }
}
