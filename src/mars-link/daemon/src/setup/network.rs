use std::fmt::Write;
use std::io;
use std::path::Path;

use serde::Serialize;

use crate::state_files::write_private_json;

const NAME_PREFIX: &str = "mars-link setup ";
const NONCE_HEX_DIGITS: usize = 5;
const PASSPHRASE_LENGTH: usize = 12;
const PASSPHRASE_SYMBOLS: &[u8; 32] = b"abcdefghijkmnpqrstuvwxyz23456789";
const QR_SPECIAL: &[char] = &['\\', ';', ',', ':', '"'];

#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct SetupNetwork {
    pub(crate) name: String,
    pub(crate) passphrase: String,
}

#[derive(Serialize)]
struct ForRoot<'a> {
    name: &'a str,
    passphrase: &'a str,
    port: u16,
}

impl SetupNetwork {
    pub(crate) fn fresh() -> io::Result<Self> {
        let mut nonce = [0; NONCE_HEX_DIGITS.div_ceil(2)];
        getrandom::fill(&mut nonce).map_err(io::Error::other)?;
        let mut name = NAME_PREFIX.to_owned();
        for byte in nonce {
            write!(name, "{byte:02x}").expect("writing to a String never fails");
        }
        name.truncate(NAME_PREFIX.len() + NONCE_HEX_DIGITS);
        let mut secret = [0; PASSPHRASE_LENGTH];
        getrandom::fill(&mut secret).map_err(io::Error::other)?;
        let passphrase = secret
            .iter()
            .map(|byte| {
                char::from(PASSPHRASE_SYMBOLS[usize::from(*byte) % PASSPHRASE_SYMBOLS.len()])
            })
            .collect();
        Ok(Self { name, passphrase })
    }

    pub(crate) fn wifi_qr(&self) -> String {
        format!(
            "WIFI:T:WPA;S:{};P:{};;",
            qr_escaped(&self.name),
            qr_escaped(&self.passphrase)
        )
    }

    pub(crate) fn hand_to_root(&self, path: &Path, port: u16) -> io::Result<()> {
        let for_root = ForRoot {
            name: &self.name,
            passphrase: &self.passphrase,
            port,
        };
        write_private_json(path, &for_root)
    }
}

fn qr_escaped(text: &str) -> String {
    let mut escaped = String::with_capacity(text.len());
    for character in text.chars() {
        if QR_SPECIAL.contains(&character) {
            escaped.push('\\');
        }
        escaped.push(character);
    }
    escaped
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn each_network_has_its_own_name_and_passphrase() {
        let first = SetupNetwork::fresh().unwrap();
        let second = SetupNetwork::fresh().unwrap();
        assert_ne!(first, second);
        let nonce = first.name.strip_prefix(NAME_PREFIX).unwrap();
        assert_eq!(nonce.len(), NONCE_HEX_DIGITS);
        assert!(nonce.chars().all(|digit| digit.is_ascii_hexdigit()));
        assert_eq!(first.passphrase.len(), PASSPHRASE_LENGTH);
        assert!(
            first
                .passphrase
                .bytes()
                .all(|symbol| PASSPHRASE_SYMBOLS.contains(&symbol))
        );
    }

    #[test]
    fn the_qr_text_escapes_what_the_wifi_format_reserves() {
        let network = SetupNetwork {
            name: "mars-link setup 1ac32".to_owned(),
            passphrase: r#"a;b,c:d\e"f"#.to_owned(),
        };
        assert_eq!(
            network.wifi_qr(),
            r#"WIFI:T:WPA;S:mars-link setup 1ac32;P:a\;b\,c\:d\\e\"f;;"#
        );
    }

    #[test]
    fn root_gets_the_name_passphrase_and_port_in_a_private_file() {
        use std::os::unix::fs::PermissionsExt;
        let dir = std::env::temp_dir().join(format!("mars-link-setup-{}", std::process::id()));
        let path = dir.join("setup.json");
        let network = SetupNetwork::fresh().unwrap();
        network.hand_to_root(&path, 41080).unwrap();
        let written: serde_json::Value =
            serde_json::from_slice(&std::fs::read(&path).unwrap()).unwrap();
        assert_eq!(written["name"], network.name.as_str());
        assert_eq!(written["passphrase"], network.passphrase.as_str());
        assert_eq!(written["port"], 41080);
        let mode = std::fs::metadata(&path).unwrap().permissions().mode();
        assert_eq!(mode & 0o777, 0o600);
        std::fs::remove_dir_all(dir).unwrap();
    }
}
