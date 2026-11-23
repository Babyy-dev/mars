use std::collections::HashMap;
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex, PoisonError};
use std::time::SystemTime;

const CACHE_FILE: &str = "icon-theme.cache";
const MAJOR_VERSION: u16 = 1;
const HASH_OFFSET_AT: usize = 4;
const DIRECTORY_LIST_OFFSET_AT: usize = 8;
const NO_NODE: u32 = u32::MAX;
const HASH_MULTIPLIER_SHIFT: u32 = 5;
const SVG_FLAG: u16 = 1 << 1;
const PNG_FLAG: u16 = 1 << 2;
const WORD_BYTES: usize = 4;
const HALF_WORD_BYTES: usize = 2;
const IMAGE_ENTRY_BYTES: usize = 8;
const NODE_NEXT_AT: usize = 0;
const NODE_NAME_AT: usize = 4;
const NODE_IMAGES_AT: usize = 8;
const IMAGE_FLAGS_AT: usize = 2;

#[derive(Debug, PartialEq, Eq)]
pub(super) struct CachedImage<'cache> {
    pub directory: &'cache str,
    pub png: bool,
    pub svg: bool,
}

#[derive(Debug)]
pub(super) struct ThemeCache {
    bytes: Vec<u8>,
    directories: Vec<String>,
}

impl ThemeCache {
    #[must_use]
    pub(super) fn parse(bytes: Vec<u8>) -> Option<ThemeCache> {
        let mut cache = ThemeCache {
            bytes,
            directories: Vec::new(),
        };
        if cache.half_word(0)? != MAJOR_VERSION {
            return None;
        }
        let list = cache.offset_at(DIRECTORY_LIST_OFFSET_AT)?;
        let count = cache.offset_at(list)?;
        cache.directories = (0..count)
            .map(|index| {
                let name_at = cache.offset_at(list + WORD_BYTES + index * WORD_BYTES)?;
                cache.text_at(name_at).map(String::from)
            })
            .collect::<Option<Vec<String>>>()?;
        cache.offset_at(cache.offset_at(HASH_OFFSET_AT)?)?;
        Some(cache)
    }

    #[must_use]
    pub(super) fn images_of(&self, icon: &str) -> Vec<CachedImage<'_>> {
        self.try_images_of(icon).unwrap_or_default()
    }

    fn try_images_of(&self, icon: &str) -> Option<Vec<CachedImage<'_>>> {
        let table = self.offset_at(HASH_OFFSET_AT)?;
        let buckets = self.offset_at(table)?;
        let bucket = usize::try_from(name_hash_of(icon)).ok()? % buckets.max(1);
        let mut node = self.word_at(table + WORD_BYTES + bucket * WORD_BYTES)?;
        while node != NO_NODE {
            let node_at = usize::try_from(node).ok()?;
            if self.text_at(self.offset_at(node_at + NODE_NAME_AT)?)? == icon {
                return self.images_at(self.offset_at(node_at + NODE_IMAGES_AT)?);
            }
            node = self.word_at(node_at + NODE_NEXT_AT)?;
        }
        Some(Vec::new())
    }

    fn images_at(&self, list: usize) -> Option<Vec<CachedImage<'_>>> {
        (0..self.offset_at(list)?)
            .map(|index| {
                let entry = list + WORD_BYTES + index * IMAGE_ENTRY_BYTES;
                let directory = self.directories.get(usize::from(self.half_word(entry)?))?;
                let flags = self.half_word(entry + IMAGE_FLAGS_AT)?;
                Some(CachedImage {
                    directory,
                    png: flags & PNG_FLAG != 0,
                    svg: flags & SVG_FLAG != 0,
                })
            })
            .collect()
    }

    fn half_word(&self, at: usize) -> Option<u16> {
        let bytes = self.bytes.get(at..at.checked_add(HALF_WORD_BYTES)?)?;
        Some(u16::from_be_bytes(bytes.try_into().ok()?))
    }

    fn word_at(&self, at: usize) -> Option<u32> {
        let bytes = self.bytes.get(at..at.checked_add(WORD_BYTES)?)?;
        Some(u32::from_be_bytes(bytes.try_into().ok()?))
    }

    fn offset_at(&self, at: usize) -> Option<usize> {
        usize::try_from(self.word_at(at)?).ok()
    }

    fn text_at(&self, at: usize) -> Option<&str> {
        let rest = self.bytes.get(at..)?;
        let length = rest.iter().position(|&byte| byte == 0)?;
        str::from_utf8(&rest[..length]).ok()
    }
}

fn name_hash_of(name: &str) -> u32 {
    let mut bytes = name.bytes().map(|byte| i32::from(byte.cast_signed()));
    let Some(first) = bytes.next() else {
        return 0;
    };
    bytes.fold(first.cast_unsigned(), |hash, byte| {
        (hash << HASH_MULTIPLIER_SHIFT)
            .wrapping_sub(hash)
            .wrapping_add(byte.cast_unsigned())
    })
}

#[derive(Clone, Copy, PartialEq, Eq)]
struct FileStamp {
    modified: SystemTime,
    length: u64,
}

struct Loaded {
    stamp: FileStamp,
    cache: Option<Arc<ThemeCache>>,
}

static LOADED: Mutex<Option<HashMap<PathBuf, Loaded>>> = Mutex::new(None);

fn stamp_if_fresh(theme_dir: &Path, file: &Path) -> Option<FileStamp> {
    let metadata = fs::metadata(file).ok()?;
    let stamp = FileStamp {
        modified: metadata.modified().ok()?,
        length: metadata.len(),
    };
    let folder_changed = fs::metadata(theme_dir).ok()?.modified().ok()?;
    (folder_changed <= stamp.modified).then_some(stamp)
}

#[must_use]
pub(super) fn fresh_cache_of(theme_dir: &Path) -> Option<Arc<ThemeCache>> {
    let file = theme_dir.join(CACHE_FILE);
    let stamp = stamp_if_fresh(theme_dir, &file);
    let mut loaded = LOADED.lock().unwrap_or_else(PoisonError::into_inner);
    let loaded = loaded.get_or_insert_with(HashMap::new);
    let Some(stamp) = stamp else {
        loaded.remove(&file);
        return None;
    };
    if let Some(known) = loaded.get(&file).filter(|known| known.stamp == stamp) {
        return known.cache.clone();
    }
    let cache = fs::read(&file)
        .ok()
        .and_then(ThemeCache::parse)
        .map(Arc::new);
    loaded.insert(
        file,
        Loaded {
            stamp,
            cache: cache.clone(),
        },
    );
    cache
}
