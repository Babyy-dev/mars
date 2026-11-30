# mars-store-catalog

The Store's catalog file (`.mcat`): written once a day by `mars-store-build` on GitHub, read by
`mars-store` on the laptop. The words (App, Package, Variant, Category, Subcategory, Today,
Popularity) are the ones in `../../GLOSSARY.md`.

## Why the layout looks like this

- The reader maps the file and reads fields where they lie, so opening costs nothing however
  many apps there are, and memory is shared page cache rather than a parsed copy. Every field is
  a fixed-width little-endian number at a known offset; text is a `{offset, len}` pair into one
  string pool; lists of apps are `{start, count}` pairs into one pool of `u32` app indexes.
- Open checks only the header and the section table (every section inside the file, sizes that
  match the header's counts). Each record, text and list is bounds-checked and UTF-8-checked
  when it is read, so a damaged file gives an error from that read and never a panic.
- The sha256 trailer is checked once, by `verify`, on the freshly downloaded bytes before they
  replace the old file. Open skips it: hashing would read every page, cold ones included.
- Hot data first, cold data last. Sections are laid out APPS, SEARCH, CATEGORIES, SUBCATS,
  TODAY, LISTS, AUR, POP, STRINGS, COLD, and the writer adds texts to the pool in that order
  too: every app's search text first (a key press scans only that run), then the row fields,
  and the cold fields (descriptions, screenshots, releases) last, so a scroll through rows never
  touches description pages.
- Unknown section kinds are skipped, so a field can be added within format 1 as a new section.
  Anything that changes an existing record bumps `FORMAT` and the `-vN` in `CATALOG_URL`; the
  builder keeps publishing every major still read, and a reader refuses a format it doesn't know
  and keeps its old file.

## Brand colours

An app record's brand is two colours: the light theme's where format 1 always had it, the dark
theme's in what were the record's last three pad bytes, marked by `FLAG_BRAND_DARK`. Readers
from before ignore both; a reader meeting a file from an older writer (brand flag, no dark
flag) uses the light colour for both themes. That kept the change inside format 1.

## Why the mmap is sound

The bytes under a mapping must not change while a slice of them lives. `mars-store` only ever
replaces the catalog by writing `catalog-v1.mcat.part` and renaming it over the old name: the
old inode, and so every open mapping of it, stays intact until the last `Catalog` drops. Never
write into, truncate or copy over the live file in place: truncation turns reads into SIGBUS and
an in-place write changes bytes Rust treats as immutable.

## Writer input

- Apps, AUR packages and popularity rows must come sorted by id or name (byte order, no
  repeats): the reader finds them by binary search, and Today names apps by their index in that
  order. The writer refuses unsorted input rather than sorting, so the builder's indexes stay true.
- The writer derives the category lists (by popularity, ties in id order) and the subcategory
  chips: an app's non-main freedesktop ids (desktop and toolkit ids like GTK and `X-` vendor ids
  excluded) under each of its categories, kept only when at least 2 subcategories have at least
  3 apps. Chip names go through `sentence_case`, the same helper the reader side uses.
- The search text is the builder's: it must already be `mars-textmatch`'s normal form of the
  name, keywords, package and category and subcategory names.

## Link rules

`normalized_homepage`, `is_generic_homepage`, `stripped_name` and `package_matches_app` are the
builder's tier-2 rule, kept here so the laptop's re-check of an AUR link and the daily build can
never disagree. The suffix list is the measured one (`-bin`, `-git`, `-appimage`, ...), stripped
up to three deep; `-qt`, `-gtk`, `-cli` stay, since they name different products.
