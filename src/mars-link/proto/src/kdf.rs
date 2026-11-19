use blake2::Blake2s256;
use hkdf::SimpleHkdf;

pub(crate) const KEY_LEN: usize = 32;

#[must_use]
pub(crate) fn derive_key(secret: &[u8], salt: Option<&[u8]>, label: &[&[u8]]) -> [u8; KEY_LEN] {
    let mut key = [0; KEY_LEN];
    SimpleHkdf::<Blake2s256>::new(salt, secret)
        .expand_multi_info(label, &mut key)
        .expect("a 32-byte output is within HKDF-BLAKE2s's limit");
    key
}
