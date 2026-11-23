# files/archive

Archives browse as folders: `/home/u/a.zip/dir/x.txt`. Facts the code can't show.

## The system's library does the format work

- Every format is read by libarchive (the library bsdtar, pacman and the desktop's archive
  tools use): zip, 7z, tar and tar.gz/xz/zst/bz2/lz4, rar, iso, cpio, cab, ar/deb, rpm, xar.
  We never parse a format ourselves.
- libarchive is `dlopen`ed (`util/libarchive.rs`), only inside the helper child. Linking it
  into mars-core would cost the resident daemon ~1.5 MB PSS and 19 libraries it never uses.
- No crate is used: the ones that wrap libarchive open archives through a read callback,
  which makes libarchive read a zip as a stream (the whole file) instead of its central
  directory.
- The tools' text listings are not parsed: `bsdtar -tv` escapes newlines ambiguously and
  prints minutes, `7z l` turns a newline into `_`.

## Untrusted bytes stay in a child

Listing and extraction run in `mars-core helper` children (`util/helper.rs`), ops
`archives.list` and `archives.extract`. A crafted archive can crash only that child; the
listing then shows the archive's `error`. Each call gets its own child that exits with the
call (extraction changes the child's working directory, so two can't share one).

## Locale

Rust never calls `setlocale`, so libarchive runs in "C" and returns NULL for every zip name
flagged UTF-8 that isn't ASCII. The child sets `LC_CTYPE=C.UTF-8` once; names then come
back as stored. Zip names without the UTF-8 flag that aren't valid UTF-8 are CP437 (what
DOS-era and Windows zip tools wrote); other formats show them lossily. libarchive's own
`hdrcharset=CP437` option is not used: it would also re-decode the UTF-8 names Linux zip
tools write without the flag.

## Names

- Split on `/`; empty and `.` parts dropped; a leading `/` dropped (listed under the
  relative name); any `..` part, or a name under an entry that isn't a folder (a symlink
  followed by `link/x`), is skipped and counted in `skipped`.
- The same name twice: the last one wins, as tar extraction does.
- Folders missing from the archive are made from the paths below them.

## Extraction safety

libarchive's disk writer with `SECURE_NODOTDOT | SECURE_SYMLINKS | SECURE_NOABSOLUTEPATHS`
refuses climbing names, absolute names and writing through a symlink an earlier entry made;
refused entries are counted (`refused`), the rest go on. Paths are rewritten relative to
the target folder by our own name rules first. Symlinks are written as links. Modes are
kept without setuid/setgid (no `EXTRACT_PERM`), times are kept.

Bomb guard: an entry stops past its declared size; the whole extraction stops past 1000x
the archive's size (or the declared total when larger): `bomb`.

## Lifetime (zero idle cost)

- The index is built when the first folder inside an archive is followed, shared by every
  topic on that archive, dropped with the last. The archive's folder is watched while the
  index lives; a write or rename of the archive's name re-reads it.
- tar.* must be decompressed whole to list (a 263 MB tar.gz: 4.7 s; zip of the same files:
  0.7 s, 7z: 0.16 s): `files.place.archive.loading` with `fraction` meanwhile, and each note
  from the child is added to the index at once, so the folders met so far list while it reads.
- The child sends entries in notes of up to 2,000 (or every 250 ms), each entry a short
  array `[name, kind, size, modified_ms, encrypted]` (keys per entry nearly doubled the bytes
  the core parses).
- Measured (release, 83k entries, load ~20): first rows 0.11-0.27 s for every format; whole
  index zip 0.65-0.8 s (libarchive alone 0.33 s), 7z 0.45-0.6 s (0.14 s), tar.gz 3.5-4.1 s
  (3.0 s), tar.zst 1.4-1.6 s (1.5 s); building the index in the core ~0.25 s of that. Child
  PSS while listing 9-35 MB; the child is gone right after. Keeping the index in the child
  and serving folders on request would save ~0.3 s once per open but keep a 20-35 MB process
  alive while the archive is browsed, so the index lives in the core and only while followed.
- `files.unpack` copies one entry to `$XDG_RUNTIME_DIR/mars/files/archives/DEV-INO-SIZE-MTIME/`
  (read-only file) for apps, previews and Quick Look; the folder is removed when the archive's
  index is dropped. An app that reopens the file after that finds it gone.

## Passwords

- libarchive reads ZipCrypto and WinZip AES zips with a passphrase; it can't read encrypted 7z
  (neither encrypted headers nor content). Those go to the `7z` tool (`sevenzip.rs`), chosen by
  the file's 7z signature, only once a password is known. The tool's listing (`l -slt`, run with
  `TZ=UTC0` so times read as UTC) turns a newline in a name into `_`; that loss is accepted for
  this one case. Its extraction lands in `.unpacking` and the picks are moved out; the bomb guard
  is `RLIMIT_FSIZE` set to the limit in the child (the tool dies of `SIGXFSZ`: `bomb`).
- The password reaches the child in the call's arguments (the helper's pipe) and `7z` on its
  stdin, never a command line: `/proc/PID/cmdline` is readable by every user here.
- Browsing: an `encrypted` listing or unpack adds a `files.archive_password` prompt owned by
  `files`; the answer lives in that archive's entry in `Archives` and is dropped with its index.
  A wrong one asks again with `error` and a rising `failed`. Unpacks wait on the prompt.
- Asked once: a password that opened the listing or an unpack is also put in `Unlocked`
  (`unlocked.rs`), the one in-process map `files` and `fileops` share, keyed by the archive's
  `Identity` (dev, inode, size, mtime ns; the child stats it while listing, so the core never
  does). It leaves with the index (or a re-read: a changed archive is a new identity). Extract
  jobs look there first and ask (prompt owned by `fileops`, with the job's `window`) only when
  it isn't there or no longer opens the archive. It never reaches a client or the disk.

## Where copies land

`files.unpack` copies go under `$XDG_RUNTIME_DIR/mars/files/archives` for the live core and under
the core's `--dir` (`files/archives`) for dev and test profiles.

## Edits (rebuild.rs, op `archives.rebuild`)

- The system's tools write every format: `7z` for zip and 7z, `bsdtar` for tar.*. Both run in
  the helper child (background slice) with `stop_with_core`, so killing the helper on cancel
  kills the tool. Writable: zip, 7z and tar with gzip, bzip2, xz, zstd, lz4, lzip, lzma or
  compress (`Tool::for_format` on libarchive's format name, `Tool::for_type` on the MIME at
  admission). rar has no free writer; iso, deb, rpm, cpio and cab stay read-only.
- The child opens the archive without following links and refuses with `changed` unless it
  is still the file the job listed (dev, inode, size, mtime).
- 7z: `d`, `rn` and `a` change their archive in place (a temp file renamed over it), so the
  child first copies the archive into the work folder and runs them on the copy. `-spd` keeps
  names from being wildcards, `--` keeps them from being switches, `-snl` stores links as
  links. The password goes on stdin, three times (7z asks once to open encrypted headers and
  again for the new entries); `-p` with no value would mean an empty password. New zip entries
  get AES-256. A 7z with encrypted headers keeps them.
- tar: one `bsdtar -c` reading the old archive as `@-` (the checked fd on stdin), the filter
  picked from the old file's first bytes, threads on for xz and zstd. `--exclude` would also
  drop added files of the same name, so removes, renames and the staged folder's prefix are
  all `-s` rules: removes map to an empty name (skipped), renames keep a leading `./`.
  Patterns are basic regular expressions anchored at both ends; `\ . [ ] * ^ $` are escaped,
  and `~` and `\` in the new name. Removes leave link targets alone (`HS`), renames also
  rename hard link targets (`S`).
- Progress: the bytes the tool has written in the work folder against the expected size (the
  old archive plus what is added), per 7z pass; the tools' own output is not parsed.

## Not here yet

A disk cache of tar.* indexes. On FUSE and network mounts the folder read finds the archive
in its helper, and listing and unpacking run in helper children with a time limit on the
planning; an extract job splits its paths there through `archives.split`. Its own writes into
`into` still run in the job's thread. Edits there answer `read_only`.
