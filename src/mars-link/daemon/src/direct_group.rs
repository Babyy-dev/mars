use std::io;
use std::path::Path;

use base64::Engine;
use base64::engine::general_purpose::URL_SAFE_NO_PAD;
use mars_link_proto::DirectGroup;
use serde::Deserialize;
use serde::Serialize;

use crate::state_files::read_json;
use crate::state_files::write_private_json;

const GROUP_FILE: &str = "group.json";
const NAME_PREFIX: &str = "DIRECT-ml-";
const LONGEST_NAME: usize = 32;
const PASSPHRASE_BYTES: usize = 18;

#[derive(Serialize, Deserialize)]
struct StoredGroup {
    name: String,
    passphrase: String,
}

pub(crate) fn load_or_create(state_dir: &Path, laptop_name: &str) -> io::Result<DirectGroup> {
    let path = state_dir.join(GROUP_FILE);
    if let Some(stored) = read_json::<StoredGroup>(&path)? {
        return Ok(DirectGroup {
            name: stored.name,
            passphrase: stored.passphrase,
        });
    }
    let mut secret = [0; PASSPHRASE_BYTES];
    getrandom::fill(&mut secret).map_err(io::Error::other)?;
    let stored = StoredGroup {
        name: group_name(laptop_name),
        passphrase: URL_SAFE_NO_PAD.encode(secret),
    };
    write_private_json(&path, &stored)?;
    Ok(DirectGroup {
        name: stored.name,
        passphrase: stored.passphrase,
    })
}

fn group_name(laptop_name: &str) -> String {
    let mut name = NAME_PREFIX.to_owned();
    name.extend(
        laptop_name
            .chars()
            .filter(|character| character.is_ascii_alphanumeric() || *character == '-')
            .take(LONGEST_NAME - NAME_PREFIX.len()),
    );
    name
}
