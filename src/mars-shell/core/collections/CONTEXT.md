# mars-wallpaper-collections

The rules about wallpaper collections that both core (`daemon/src/modules/wallpaper`) and the
thumbnail job (`mars-wallpaper-thumbs`, run on GitHub) need, so the two can never disagree about
which pictures a collection holds or what a made-ahead thumbnail is called. Words: Collection in
`../../GLOSSARY.md` (Wallpaper). Caching, replies and anything else only core does stay in core.

## GitHub facts the rules rest on

- A collection is `OWNER/REPO` or `OWNER/REPO/FOLDER` (any depth). Every part is ASCII letters,
  digits, `-`, `_` or `.`, never `.` or `..` alone: the name goes into API URLs and core's cache
  file names.
- One request lists a whole repo: `/repos/OWNER/REPO/git/trees/HEAD?recursive=1`. A folder
  collection keeps the pictures under it; several collections of one repo share the listing.
  GitHub cuts a very large tree short and says so with `truncated`.
- A blob under 1 KiB in a picture repo is a Git LFS pointer (a text file naming the real
  object): `raw.githubusercontent.com` serves the pointer, `media.githubusercontent.com/media/`
  serves the picture. Picture URLs name the branch `HEAD`, like the listing.
- A picture's git blob sha changes whenever its bytes do, so a thumbnail named by it is never
  stale, only missing. `BlobSha` accepts only 40 lower-case hex digits: the sha becomes a path
  in a URL and on disk (core's thumbnail cache is named by it too), and a SHA-256 repo's 64-digit ids simply get no made-ahead thumbnail: `pictures_in` parses
  each sha once and lists such a picture with `sha: None`.

## Made-ahead thumbnails

`github.com/marsian83/mars-wallpaper-thumbs` keeps `thumbs/AB/SHA.jpg` (`AB` the sha's first two
digits, so no folder holds more than a few hundred files). A thumbnail covers 480×300, keeps the
picture's shape and is never enlarged (`mars_picture::Picture::covering`), as core's own shrink
does; the size lives here so both sides ask for the same one.

## Default collections

What Mars offers by default is base.toml's `recolour` plus every `schemes/*.toml`'s
`wallpapers`, in the dotfiles' `theme/` folder. The theme module reads the same files through
`recolour_collections`, `scheme_collections`, `string_list` and the layout constants here; the
job reads them with `default_collections`. Like core, it skips a scheme it can't read, but hands
the skipped ones back (`skipped_schemes`) instead of dropping them quietly: the job then refuses
to squash, since a missing scheme would let a squash delete that scheme's thumbnails. An
unreadable `base.toml` or `schemes/` folder is still an error. `COLLECTION_FORMS` is the one
wording of what a collection name may be, for every message that asks for one.
