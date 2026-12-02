# mars-wallpaper-thumbs

Makes the made-ahead wallpaper thumbnails (`../collections/CONTEXT.md`) for the public repo
`marsian83/mars-wallpaper-thumbs`, whose daily workflow builds and runs it: never installed,
not in the Makefile's `-p` list.

`mars-wallpaper-thumbs THEME_DIR OUT_DIR [--squash]`: THEME_DIR is the dotfiles' `theme/`,
OUT_DIR the thumbs repo's checkout.

## Runs

- Each repo is listed once, however many collections name it, and a daily run skips a repo
  whose tree sha and folders asked for (`""` for the whole repo) match `state.json`.
- `state.json` is `{"repos": {REPO: {"folders": [...], "tree": SHA}}, "failed": {BLOB_SHA:
  DAY}, "squashed": DAY or null}`, days as `YYYY-MM-DD` (UTC). It is rewritten (to `.partial`,
  then renamed) after every repo, so a crash or the workflow's timeout keeps what was done; the
  thumbnails already on disk are found by the next run's existence check. The older shape (the
  `repos` map alone, at the top level) reads as an empty state: the next run lists every repo
  again and makes only what is missing.
- Only pictures without a thumbnail are fetched (through a `Curl` configured in `main.rs`: its
  own agent, 40 MB cap, two-minute limit, given up after a minute's stall, https only, the
  listing too), eight at a time on threads; each is decoded (mars-picture refuses one that
  describes too many pixels before allocating, `../picture/CONTEXT.md`), covered and written as
  `.partial`, then renamed into place.
- A picture that fails for any reason is logged, recorded under `failed` with the day, and the
  repo is still marked seen, so a picture that is too large or undecodable isn't fetched again
  every day. Failed pictures are retried only by a squash run, which revisits every repo
  anyway; until then Settings shrinks the original itself. A repo that fails to list keeps its
  old state and is listed again the next day. A truncated listing still makes the pictures it
  names but never marks the repo seen (its tree sha would match tomorrow and hide the rest).
  Nothing one picture or repo does ends the run.
- `Http` is passed in (`Refresh::http`), so the tests run the job against recorded answers.
- Messages go to the workflow log as GitHub annotations (`::warning::`), escaped as GitHub's
  workflow commands require (`%`, CR, LF), since picture paths come from other people's repos
  and a line break in one could otherwise start a workflow command of its own.

## Squash

`--squash` also revisits unchanged repos and retries failed pictures, then deletes every file
in a shard folder under `thumbs/` no listed picture names (leftover `.partial` files included;
files beside the shards, such as a `.gitkeep`, are left alone), forgets failures of pictures no
longer listed, and records the day in `squashed`.

When any repo couldn't be listed or came back truncated, or a scheme file couldn't be read, an
incomplete listing would delete live thumbnails: the squash then deletes nothing and forgets no
failure, warns (a `::warning::` annotation on the run), and still records the day and exits 0.
A squash that failed outright instead would make every following day a squash run (the
30-day rule) re-downloading every failed picture, and the history would stop being squashed
while a third-party repo stays unreachable; leftover thumbnails only cost space until the next
squash. The annotation, repeated by every daily run that hits the same repo or scheme, is what
flags the problem.

The workflow decides when to squash: when `squashed` is 30 or more days old, missing, or asked
for by hand. It then replaces `main` with one commit, keeping the repo's history about a month
deep; a run that failed or was cut short commits only what it added.

## Matching core

Core shrinks a picture itself with `mars-recolour --cover 480x300`; this binary calls the same
`Picture::covering` and `Picture::save_jpeg` (quality 92) directly, so a thumbnail is the same
picture whichever side made it.
