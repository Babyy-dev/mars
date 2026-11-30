# mars-store-build

Builds the Store's catalog (`mars-store-catalog`) once a day, run only by the GitHub job: never
installed, not in the Makefile's `-p` list. Words: `../../GLOSSARY.md` (Store).

## Inputs (all public, fetched fresh each run)

- Flathub content: `dl.flathub.org/repo/appstream/x86_64/appstream.xml.gz` (~11 MB, one
  gzip member). `type="desktop"` is AppStream's old spelling of `desktop-application`; addons,
  runtimes and console apps are skipped.
- Arch AppStream catalog: the `archlinux-appstream-data` package is only a wrapper around
  `sources.archlinux.org/other/packages/archlinux-appstream-data/VERSION/REPO/Components-x86_64.xml.gz`
  (its PKGBUILD's sources). VERSION is the package's pkgver, read from `extra.db`, so the XML
  always matches the repos of the same run. `core`'s file is an empty catalog.
- Repo databases: `geo.mirror.pkgbuild.com/REPO/os/x86_64/REPO.db` for core, extra, multilib
  (Arch's own CDN mirror). Each is a gzip tar of `NAME-VERSION/desc` files (plus directory
  entries and pax headers, skipped); names stay under tar's 100-byte field.
- AUR: `aur.archlinux.org/packages-meta-ext-v1.json.gz` (~15 MB), the one AUR dump that
  carries Provides. `OutOfDate` is a timestamp or null; missing Provides means none.
- The curated file, given as the only argument (`mars/.local/share/mars/store/curated.toml`).

## Linking (measured 2026-11-28, scripts in the store research notes)

- Only two rule tiers link content to a package: a Flathub id or desktop id equal to an Arch
  catalog id or desktop id (case and `.desktop` ignored), and an equal normalized homepage plus
  a package name that, stripped of variant suffixes, equals the app's name or its id's last
  segment. URL-only and name-only matches were 12-15% wrong and only ever become suggestions.
  `normalized_homepage` and `package_matches_app` live in `mars-store-catalog` because the
  laptop re-checks every AUR link with the same rule against live AUR data.
- The winner order (repo, the app's own name, prebuilt, plain, shorter, more popular) also
  applies to id links, where the research ranked without the name step; there every candidate
  is a repo package, so the step only orders one Arch component's several packages.
- One app per package: when two apps want one package, neither keeps it (kate and kwrite both
  ship in `kate`); a curated link is the way to settle it. Arch catalog apps no Flathub app
  took become apps of their own on the same rule.
- AUR packages that earn a full page by the vote rule but have no content anywhere become
  apps named by their stripped name (17 popular apps exist only as `-bin`). Whether one is
  really an app (has a `.desktop` file) is only known from its git clone, which the catalog
  writer does; the name rule here only keeps out language bindings and shared libraries.
- Arch ships an older major as the package name plus a version (`fltk1.3` beside `fltk`, both
  "FLUID"). Such a package's app folds into the unversioned one when both have the same display
  name or app ids that differ by that same version (a shared prefix alone never does; AUR-only
  apps have neither, so never fold). It reaches the laptop as a `Joins` variant fix, since
  variant rows are built there from fixes; a curated `alone = true` keeps it an app of its own.
- `full_page` is true for repo apps and curated links and the vote rule's result for AUR ones.

## Run

`mars-store-build CURATED_TOML OUT_DIR CACHE_DIR`. OUT_DIR gets `catalog-v1.mcat.gz`,
`icons/HASH.png` (every icon the catalog names; names are content hashes, so the data repo
only ever adds files) and `broken.txt` (curated lines that broke and why, plus screenshots that
answered 404/410). CACHE_DIR is kept between runs by the job (actions/cache):
`screenshots.tsv` (BlurHash per thumbnail URL), `icons.tsv` + `icons/` (rendered icons by
Flathub URL), `today.tsv` (App of the Day history), `aur/NAME` (shallow AUR clones). Each run
rewrites the tables with only what it used, so the cache never grows past one catalog.

## Content

- Text: Flathub's component first, then the Arch catalog's, then (AUR-only apps) the clone's
  `.desktop` and the AUR description. Only unlocalized elements are read. A `<ul>`/`<ol>` is
  one paragraph of `• item` lines.
- Flatpak-only paragraphs: a paragraph naming Flatpak or Flathub is dropped, unless the app
  itself is about Flatpak (its name or summary says so); then only ones with packaging words
  (unofficial, sandbox, `flatpak run`, permissions...). A dropped paragraph ending in `:` takes
  the next one with it (the command it introduced). Release notes get the same rule.
- Brand colours, one per theme: Flathub's primary for that scheme, else the unschemed one,
  else the other scheme's. An app Flathub gives none takes its logo's: the hue with the most
  chroma (OKLab, grey pixels and see-through ones skipped, three 30° hue bins summed), kept only
  when at least 4% of the logo's solid pixels carry it, set at a fixed lightness per theme
  (OKLab L 0.90 light, 0.42 dark) with its chroma capped and pulled into sRGB. A grey logo gets
  none, so its page has no band. Flathub's colours are left as they are: designers picked them.
- Screenshots: the largest thumbnail up to 1248 px wide is shown; the smallest one is fetched
  once for its BlurHash (4x3, own encoder, image shrunk to 32 px first). https only, at most 10.
  Releases: newest 10 with a date.
- Icons: Flathub's 128 px remote icon (kept byte for byte when already a 128 px PNG), else the
  Arch catalog's cached 128 px icon (JPEG XL, from `icons-128x128.tar.gz` beside the XML),
  else the AUR clone's PNG named by the `.desktop` Icon. All become 128 px PNGs.
- `homepage` is stored normalized (the laptop's AUR re-check compares it); the desktop id is
  the Arch catalog's when there is one, since that is what the repo package installs.
- Popularity: pkgstats `/api/packages?limit=10000&offset=N` (percent of samples), for apps,
  AUR records and the POP rows; ordering only. Rich = has description and screenshots.

## Today

App of the Day: rich, branded (Flathub's or the logo's colour), with screenshots; picked by a seeded hash of the day among
apps not shown in the last 60 days (`today.tsv`); a rerun the same day keeps the pick. Apps
of the Week: two rich apps seeded by the Monday-based week. List cards: a cycle of the curated
`[[list]]`s (apps not in the catalog left out) followed by each category's top 4 rich apps,
titled with the category's name; each day shows the next two. Recently updated: rich apps
whose package was built or modified in the last 14 days, newest first.
