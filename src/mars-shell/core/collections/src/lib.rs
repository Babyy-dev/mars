mod blob_sha;
mod collection;
mod default_collections;
mod made_ahead;
mod picture_url;
mod tree;

pub use blob_sha::{BlobSha, NotABlobSha};
pub use collection::{COLLECTION_FORMS, Collection, NotACollection, is_inside};
pub use default_collections::{
    BASE_FILE, DefaultCollections, SCHEME_EXTENSION, ThemeFileError, default_collections,
    recolour_collections, scheme_collections, scheme_files, schemes_dir, string_list,
};
pub use made_ahead::{MadeAhead, THUMB_EXTENSION, THUMB_HEIGHT, THUMB_WIDTH, THUMBS_FOLDER};
pub use picture_url::{RepoFile, repo_file_of_url};
pub use tree::{ListedPicture, Tree, trees_url};

pub const MAX_PICTURE_BYTES: u64 = 40 * 1024 * 1024;
