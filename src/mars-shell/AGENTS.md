# mars-shell

The rewrite of the Python shell (`../mars-legacy`, Python + GTK) as a Rust daemon and a Qt Quick UI.
Today's shell is the floor, not the ceiling: keep everything the user relies on, and improve
where the new design makes something clearly better (see "Parity and improvements" below).
Start every session by reading `PROGRESS.plan.md`: what is in flight, the small leftovers, and the improvements the user can veto.

## Code comments and context files

- Write no code comments. If code needs a comment to be understood, it isn't self-explanatory:
  rename, split, or restructure it until it is. A human reviewer must be able to follow every file
  from the code alone.
- The only comments allowed:
  - `// SAFETY:` above an `unsafe` block, stating the invariant that makes it sound.
  - Lint suppressions carry their reason in the attribute (`#[expect(lint, reason = "...")]`),
    not in a comment.
- A `CONTEXT.md` explains what the code can't show: a fact from outside the code (a D-Bus
  service's quirk, a kernel interface, a protocol limit, why today's Python did something odd that
  we must copy), a boundary that spans several files, or a decision and the alternative it beat.
  Add one only for that, not for every folder.
  - Read a folder's `CONTEXT.md` before changing files there, and update it in the same change
    when the logic it describes changes.
  - It never narrates the code (what a function does, the order of calls). That belongs in names.
  - At most 400 lines. When one grows past that, split it by subfolder. `tools/check` fails above
    500.
  - Context files exist to save agents from reading every file. Humans should never need them to
    understand the code.
- A `CONTEXT.h.md` is written by humans only. Never edit it, and treat its decisions as
  overriding everything else, including this file.
- Mid-plan documents (progress logs, plans, scratch notes) are named `NAME.plan.md`. The repo's
  `.gitignore` skips `*.plan.md`, so they are never committed. They are not context files; when
  a fact in one is still true of the code, move it into the right `CONTEXT.md` and delete the plan.
  The records of the rewrite (parity notes, bake-off, measurements, spikes) are archived in
  `~/.cache/mars/shell-records/`, outside the repo.

## No telltale signs of generated code

A reviewer should not be able to tell an agent wrote it. That means none of the following:

- Comments that restate code, section-divider comments, `// TODO`, `// NOTE`, commented-out code.
- Defensive code for states that cannot happen. Handle what can happen; let the type system rule
  out the rest.
- Special cases bolted on for one value or one caller. Find the general rule instead, or write
  down in `PROGRESS.plan.md` why the special case is a real requirement.
- Fallbacks nobody asked for, retries and sleeps that hide a race, swallowed errors.
- Parameters, config, traits or generics for variation that doesn't exist yet.
- Wrappers that only pass through, helpers used once that don't name a real idea.
- Names like `handle_data`, `process`, `manager`, `helper`, `util`, `new_x`, `x2`, `do_x_impl`.
- Debug prints, `dbg!`, leftover logging of every step, unused imports or variables.
- Marketing words in strings and docs (robust, seamless, powerful, leverage, comprehensive).
- Names of products or companies the design was inspired by, anywhere.

## Readable code

- Names carry the meaning comments would have. A function name says what it gives back or what
  it changes; a variable name says what it holds, in the domain's words (`sink_volume`, not
  `val`). Whole words, no invented abbreviations.
- Numbers with meaning are named constants with their unit in the type
  (`const RELEASE_AFTER: Duration`), never bare literals in logic.
- One idea per function. If a reviewer has to keep more than a screen in their head, split it.
- Prefer early returns over nesting. Three levels of indentation inside a function is a smell.
- Code that changes together lives together: a feature's logic, tests and context sit in its own
  folder, not spread by layer.
- Look first before writing a helper: a second copy of logic is a hidden link that will drift.

## Layout

```
core/            Rust workspace: the system daemon (rules: core/RUST-RULES.md)
  proto/         the wire protocol: messages, framing, merge patches, list diffs, a client
  daemon/        mars-core: hub (topics, fan-out), supervisor, front door, modules/<name>/
  ctl/           mars-core-ctl, the command line for the socket
  bench/         benchmarks
  goldens/       scripts that run today's Python and record expected outputs (*.jsonl)
  sidebyside/    probes comparing a running core against today's Python, read-only
ui/              Qt Quick UI process (rules: ui/UI-RULES.md, ui/DESIGN-RULES.md)
  src/           the C++ host: core/ (socket client), shell/ (windows, layer surfaces, frame
                 pacing), motion/ (springs), design/ (theme, icons, painted items)
  qml/design/    the design system: every control, surface and motion lives here, by kind
                 (base, controls, surfaces, motion...) and parts/<surface> (its CONTEXT.md)
  qml/<panel>/   one folder per panel, built only from qml/design
  feels.json     every spring constant, the single source for C++ and QML
  tests/         spring and theme checks, memory and latency measurements
```

- System logic lives in the core, never in the UI. The UI shows topics and sends commands.
- A panel never hand-rolls look or motion. If it needs something new, add it to `qml/design`
  and opt in, so every panel looks and moves the same way.
- The same kind of thing opens, closes and looks the same everywhere.

## Working here

- Builds go outside the repo: `~/.cache/mars/core-target` and `~/.cache/mars/ui-build`.
- Need a private copy of the repo (a worker, a reviewer, test hooks)? Take a slot instead of a new
  folder: `tools/slot claim LABEL` syncs a kept worktree to the working tree (`--rev REV` for a
  commit) and prints its exports (`TREE`, `CARGO_TARGET_DIR`, `MARS_UI_BUILD_DIR`). Its builds stay
  warm, so a build there recompiles only what changed. Put `eval "$(tools/slot env N)"` in front of
  each command, `git -C "$TREE" diff` is your change alone, and `tools/slot release N` when done.
- Plain `cargo test` and `cargo build` use the dev profile; checks use `--profile quick`. Neither
  is what ships: `setup.sh` builds `--release`.
- `tools/check` runs every check (format, lints, the comment rule, context file sizes, tests).
  A change is done when it passes.
- Test against the dev profile (`mars-core --profile dev --dir <tmp>`): it refuses every command
  that would change the system. Acting commands are tested only with the user present:
  never start a core with `--allow` on your own, not even to see a confirm prompt.
- UI tests run on a headless Hyprland output, never on the user's screen, and never take
  keyboard focus. Give a 10 s warning before anything that could blink a screen or move focus.
- Stop processes you started by pid. Never `pgrep -f` or `pkill -f`.
- Nothing runs PAM unattended (failed attempts lock the account).
- Keep private data (messages, network names, calendars, contacts) out of the repo, out of test
  output, and out of kept screenshots.

## Parity and improvements

- Keep exactly: anything the user's hands and eyes rely on. Keyboard shortcuts, what Enter and
  Escape do, where things are, what each row and control does, the look, the motion feel,
  data that must be right (calendar times, notification rules, launcher results).
- Improve freely, without asking first, when it is clearly better, small in reach, and can't
  lose data or break a habit: a bug in the Python, a stale value that should be live, a missing
  loading or error state, a jump that should be smooth, a slow path. Log each one in
  `PROGRESS.plan.md` under "Improvements" in one line, so the user can veto it.
- Ask the user first for anything bigger: a new feature, a changed layout, a removed behaviour.
- Prove logic with goldens recorded from the Python (exact results matter). Prove visuals with
  one side-by-side screenshot and the user's eye, not with exhaustive pixel or timing sweeps.
  Measure performance when there is a reason to suspect it, a few runs, then move on.
- Never commit unless the user asks.
