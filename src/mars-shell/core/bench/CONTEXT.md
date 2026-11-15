# Benchmarks

The measurements of INTERFACE.md section 1.5. Every case is 5 runs. A run's samples give its median, p95, p99 and
worst; a case's summary (one JSON line) is the median of the runs' medians, the median of their
p95s and p99s, the worst run's p95 and p99, and the worst sample of all, in microseconds.

## Running

- `bench/run.sh` (from `core/`, after `cargo build --release`) runs M1, M2 and M6. It is loud
  (M2 under load keeps every CPU busy), so it waits while `$XDG_RUNTIME_DIR/mars-next-measuring`
  exists, as every measurement here does. The dev core it starts runs beside the live shell
  (observe mode, read-only); it, the load and the D-Bus test server are stopped at the end.
  `$work/m1` is deleted at the end because it holds the clipboard history.
- `python3 -I bench/idle.py [SECONDS] [--playing] [--shown SURFACE]` (default 120 s): core at
  rest.
- `python3 -I bench/launcher.py SEQUENCES.json` then `launcher SOCKET SEQUENCES.json`: the
  launcher's hot path in today's Python and through core, on the same keystrokes.

## What each one measures

- **M1** (`m1 OUTDIR`): serde encoding (as core does) and decoding (as a Rust ui would) of the
  exact line core sends, 200 times a run. Cases: the clipboard history as rows (read from
  `cliphist list`, never stored outside OUTDIR), a synthetic 1,000-row clipboard with
  400-character previews (what the design expected), a 2,000-row launcher list, the emoji table,
  and one small patch. Data is normalized first, as core holds it. Each line is also written to
  OUTDIR for `qt/m1_decode.cpp`: `QJsonDocument::fromJson` + `toVariant`, as a Qt ui's generic
  model would decode it.
- **M2** (`m2 core SOCKET | m2 zbus-server | m2 zbus UNIQUE_NAME`): a command's round trip,
  `core.ping` to `ok`, 10,000 times a run, idle and under load (one busy loop per CPU). Compared with a D-Bus method call through the session bus
  (dbus-broker): the server serves Ping at `/org/mars/Bench` on its unique name only (no
  well-known name is claimed), prints that name and runs until killed.
- **M6** (`m6 SOCKET`): the connect burst, from connecting to having every bar topic's snapshot
  (one `sub`'s `ok` comes after all its snapshots), 200 connections a run. The topics are the
  ones the bar needs at its first frame.
- **idle.py**: wake-ups per second and PSS of a dev core with every module loaded, one
  subscriber on every topic it declares (a family such as `hypr.bar/*` as the first monitor's),
  10 s to settle, then counted over SECONDS: context switches of all its threads (voluntary +
  involuntary: each is a wake-up or a preemption) and the schedstat run count, from /proc. PSS
  from `smaps_rollup` at the end. Nothing shows and nobody types: core only hears the live
  session's own events. A task that vanishes while being read is a blocking-pool thread that
  just ended. `--playing`: the core's session bus is a private one with
  `sidebyside/fake_mpris.py` playing steadily, so media has a player to follow. `--shown
  SURFACE`: a ui connection says SURFACE shows (media: the panel, so media samples the position
  each second).
- **launcher.py**: 200 sequences, the typed prefixes of this machine's app names (lowercased, a
  word or a name up to 14 letters) and of everyday queries. Each keystroke is timed through
  `LauncherPanel.update` with a stand-in self over the real sources, read only, plus the Things
  core has. Python's GTK row building is not included: only the part core now does. The Rust
  side (`src/bin/launcher.rs`) replays the same keystrokes as `launcher.query` and times each to
  its `launcher.results` change.
