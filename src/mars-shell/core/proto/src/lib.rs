pub mod child;
pub mod client;
pub mod line;
pub mod list;
pub mod mirror;
pub mod msg;
pub mod patch;
pub mod paths;
mod places;

pub use msg::{FromCore, Kind, ListOp, Msg, Role, ToCore, TopicInfo};

pub const PROTO: u32 = 1;

pub mod topic {
    use std::fmt::Write;

    #[must_use]
    pub fn split(name: &str) -> Option<(&str, Vec<String>)> {
        let (family, rest) = name.split_once('/')?;
        let args: Option<Vec<String>> = rest.split('/').map(decode).collect();
        Some((family, args?))
    }

    #[must_use]
    pub fn join(family: &str, args: &[&str]) -> String {
        let mut out = family.to_string();
        for arg in args {
            out.push('/');
            out.push_str(&encode(arg));
        }
        out
    }

    #[must_use]
    pub fn encode(arg: &str) -> String {
        let mut out = String::new();
        for byte in arg.bytes() {
            if byte.is_ascii_alphanumeric() || matches!(byte, b'-' | b'.' | b'_' | b'~') {
                out.push(char::from(byte));
            } else {
                write!(out, "%{byte:02X}").expect("writing to a String never fails");
            }
        }
        out
    }

    fn decode(segment: &str) -> Option<String> {
        if segment.is_empty() {
            return None;
        }
        let bytes = segment.as_bytes();
        let mut out = Vec::with_capacity(bytes.len());
        let mut i = 0;
        while i < bytes.len() {
            if bytes[i] == b'%' {
                let hex = segment.get(i + 1..i + 3)?;
                out.push(u8::from_str_radix(hex, 16).ok()?);
                i += 3;
            } else {
                out.push(bytes[i]);
                i += 1;
            }
        }
        String::from_utf8(out).ok()
    }

    #[cfg(test)]
    mod tests {
        use super::*;

        #[test]
        fn arguments_round_trip() {
            let name = join("inbox.thread", &["whatsapp", "12036302@g.us", "a/b c"]);
            assert_eq!(name, "inbox.thread/whatsapp/12036302%40g.us/a%2Fb%20c");
            let (family, args) = split(&name).unwrap();
            assert_eq!(
                (family, args),
                (
                    "inbox.thread",
                    vec!["whatsapp".into(), "12036302@g.us".into(), "a/b c".into()]
                )
            );
            assert!(split("hypr.bar").is_none());
            assert!(split("hypr.bar/").is_none());
            assert!(split("x.y/%zz").is_none());
            assert!(split("x.y/%ff").is_none(), "not UTF-8");
        }
    }
}
