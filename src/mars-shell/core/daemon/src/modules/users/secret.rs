use std::hint;

pub(super) struct Secret(Vec<u8>);

impl Secret {
    pub(super) fn from_text(text: String) -> Secret {
        Secret(text.into_bytes())
    }

    pub(super) fn is_empty(&self) -> bool {
        self.0.is_empty()
    }

    pub(super) fn as_bytes(&self) -> &[u8] {
        &self.0
    }

    pub(super) fn ended_by(&self, end: u8) -> Secret {
        let mut ended = Vec::with_capacity(self.0.len() + 1);
        ended.extend_from_slice(&self.0);
        ended.push(end);
        Secret(ended)
    }
}

impl Drop for Secret {
    fn drop(&mut self) {
        self.0.fill(0);
        hint::black_box(&self.0);
    }
}
