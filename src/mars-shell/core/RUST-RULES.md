# Rust rules

Taken from Google's Rust style guide (google.github.io/styleguide/rustguide.html) where a rule
helps an application like this one, plus rules for mistakes Rust makes easy. The lints in
`Cargo.toml` (`[workspace.lints]`) and `clippy.toml` enforce what can be enforced; `tools/check`
runs them with warnings as errors. Where this file and a lint disagree, fix the lint config.

## Goals

- Readability over writeability: code is read far more often than written.
- Every rule must pull its weight. Automate a rule rather than remember it.
- Follow the wider Rust ecosystem's conventions unless a rule here says otherwise.
- This is application code with no outside consumers: favour the simple concrete version over
  generality nobody uses yet.

## Comments and docs

- No comments and no doc comments, with one exception: `// SAFETY:` above each `unsafe` block.
  Google documents public APIs; we don't, because nothing outside this workspace calls them.
  What code can't show goes in the folder's `CONTEXT.md` (see `../AGENTS.md`).
- Lint exceptions use `#[expect(lint, reason = "...")]`, never `#[allow]` and never a comment.
  `expect` fails once the exception is no longer needed, so stale exceptions can't pile up.

## Organisation

- Visibility is the module boundary. Items are private by default; `pub(super)` or `pub(crate)`
  when a sibling needs them; plain `pub` only for what another crate uses (`unreachable_pub`).
  A module's other files never reach into its internals.

- Name a file after its main item: `struct SinkVolume` lives in `sink_volume.rs`.
- `mod.rs` holds declarations, re-exports and the module's entry point, not implementation.
- No glob imports. Exceptions: `use super::*` in a test module; a `use Enum::*` inside one
  function that matches on that enum.
- No preludes of our own.
- One `use` per module path: `use std::fs;` and `use std::io::Read;`, not `use std::{fs, io::Read}`.
- Import types and traits unqualified (`Duration`, `Regex`). Call free functions through their
  module (`fs::read`, `mem::take`, `time::sleep`) so the reader sees where they come from.
  Rename on clash (`use std::io::Error as IoError`), don't qualify every use.
- Import a trait inside the function that needs it when only that function does.

## Formatting

- `cargo fmt` (100 columns, the `rustfmt.toml` here). Never `#[rustfmt::skip]`, except for a
  table whose alignment is the point.

## Ownership

- Own or borrow. Use `Arc` only when ownership is truly shared (between tasks); never `Rc`.
- Clone an `Arc` as `Arc::clone(&state)`, so a reader sees it is cheap (`clone_on_ref_ptr`).
- `.clone()` means a real copy. Don't use it to quiet the borrow checker where a borrow works.
  A clone that only exists to get past the borrow checker means the ownership is wrong: find the
  real owner, or pass the value by move.
- Shared mutable state is a last resort. `Arc<Mutex<T>>` only where several tasks truly need the
  same state; otherwise give the state one owner task and send it messages. No global
  `static Mutex`: state that matters is owned by something you can see.
- No god struct: when one struct's `&mut self` methods number in the dozens and touch disjoint
  fields, split it into the parts that change together, each owning its own fields.

## Functions

- Take the most general borrowed form: `&str`, `&[T]`, `&T`, `Option<&T>`, never `&String`,
  `&Vec<T>`, `&Box<T>`, `&Option<T>`.
- Take by value only what the function keeps (`needless_pass_by_value`).
- No `impl Into<T>` parameters: convert at the call site.
- No `bool` parameter whose meaning isn't obvious at the call site. `set_muted(true)` is fine;
  `refresh(true)` is not: use an enum (`refresh(Reason::Startup)`).
- Returning `Vec` is fine when it is the simplest thing.
- At most about 60 lines per function and 5 parameters; past that, a struct or a split is
  clearer (`too_many_lines`, `too_many_arguments`).

## Errors

- `Option` for "might not be there". `Result` for a failure the caller can act on or report.
  `panic!` only for bugs: a broken invariant, never bad input or a missing file or service.
- No `unwrap()` outside tests. Where the type system can't express an invariant, use
  `expect("...")` and state the invariant ("a parsed RRULE always has a frequency"), not the
  failure ("failed to get frequency").
- Errors are types. Inside a module, a failure the caller branches on is an `enum` (derive
  `Display` and `Error` with `thiserror`), never `Result<_, String>` and never
  `Box<dyn Error>`. `anyhow` is only for the outermost glue (startup, a task's top level) where
  the error is logged and nothing branches on it.
- Add context as errors bubble up (`.with_context(|| format!("reading {}", path.display()))`):
  the final message must say what was being done and to what.
- Ignore a `Result` only where failure is expected and harmless, and make that visible in a
  name (`send_if_listening`), never with a bare `let _ =`.
- Don't log and return the same error: the one who finally handles it logs it.
- A module's panic ends only that module's task (the supervisor restarts it). That is a safety
  net, not error handling. Never `catch_unwind`.

## Types

- A newtype when two values share a representation but must not mix: ids, levels, indices.
  Not a type alias.
- Time is `Duration` / `Instant` / `jiff` types, never a `u64` of milliseconds in a signature.
- An enum for every closed set of states or kinds. No strings or integers standing for states,
  no pairs of bools that encode four states of which three are valid.
- Named fields, not tuples, once there is more than one field or it leaves the function.
  No `.0` / `.1` on anything but a one-field newtype.
- `#[derive]` whatever can be derived. `Default` when there is a natural empty value.
- Implement std traits instead of look-alike methods: `FromStr`, `Display`, `From`/`TryFrom`,
  `Iterator`. `is_empty()` beside every `len()`.
- `#[must_use]` on functions whose result is the whole point (`must_use_candidate`).

## Traits and generics

- A trait only for generic code, `impl Trait` / `dyn Trait`, a test fake behind a real
  boundary (D-Bus, the clock, the filesystem), or an extension of a foreign type (suffix `Ext`).
  Not to group methods: use an inherent `impl`.
- Generic parameters are short and say their bound (`S: Sink`); `T` only when unbounded.
- Lifetimes are named for what they borrow (`'conn`) unless there is only one.

## Numbers

- No `as` that can truncate, wrap or change sign. Use `From` where it is lossless,
  `TryFrom` where it isn't (and handle the error), or clamp first and then convert.
  `as` is fine for `f64` → integer after an explicit `round()`/`floor()`/`clamp()`.
- Compare floats with a tolerance, never `==` (`float_cmp`), except against a value that was
  stored exactly.
- Hex literals lower case.

## Control flow

- Match or `let ... else`, never check-then-unwrap (`if x.is_some() { x.unwrap() }`).
- Early return with `let ... else` instead of a nested `if let` pyramid (`manual_let_else`).
- A `match` on an enum lists every variant when a new variant should force a decision; use `_`
  only when new variants genuinely don't matter here.
- Short iterator chains are good. A long chain gets split into named steps. Never build a chain
  in a `for` header; never `for_each` (a `for` loop reads better).
- `format!` / `write!` to build strings, never `+` or `str::replace` on a template.
- Give `.parse()`, `.into()` and `.collect()` results a typed binding rather than a turbofish
  when it reads better.
- No macros where a function, type or trait would do. `macro_rules!` only for repetition a
  function can't express.

## Async and concurrency

- One tokio runtime. Nothing blocking inside a task: no `std::fs` on a hot path, no
  `thread::sleep`, no synchronous D-Bus. Use `tokio::fs`, `spawn_blocking`, or a task.
- Never hold a `std::sync::Mutex` guard across an `.await` (`await_holding_lock`).
- Never reach into a poisoned mutex whose state a panic could leave half-changed: take it
  with `util::held_or_restart`, which ends the core so systemd starts a clean one. Only a value
  no panic can leave half-changed (replaced whole, or changed by one push, insert or remove) may
  go on with `PoisonError::into_inner`. Prefer message passing (channels, the hub's mailboxes)
  over shared locks.
- Every spawned task has an owner that stops it. No detached task outlives its module.

## Unsafe

- Only where no safe crate does the job (raw ioctls, `libc` calls `rustix` lacks).
- Wrap it in a small safe function in its own file, away from the module's logic, with a
  `// SAFETY:` comment saying why it is sound.
- No unstable features, no code before `main` (no `ctor`).

## Naming

- std conventions: `as_` (cheap borrow), `to_` (costly conversion), `into_` (consumes);
  getters without `get_`; `set_x`, `take_x`, `replace_x`.
- Constructors: `new`, `try_new` when fallible, `from_x` beside a `From` impl.
- Test names state the behaviour: `muted_sink_reports_zero_volume`, not `test_volume_2`.

## Tests

- Test behaviour through the module's interface: the socket protocol, a topic's value, a
  command's reply. Don't test private helpers that a refactor would rename.
- Golden tests compare against `goldens/*.jsonl`, recorded from the old Python shell and kept as fixed data. Never edit
  a golden to make a failing test pass.
- A test must be able to fail. One that passes whatever the code does is deleted.
- Fakes stand at real boundaries (D-Bus, sysfs, HTTP), never between our own modules.
- Tests under `tests/` may `unwrap()`; they carry `#![expect(clippy::unwrap_used, reason = ...)]`.

## Dependencies

- Add a crate only when it does real work we'd otherwise maintain. Prefer crates already in
  `Cargo.lock`. Pin versions in `[workspace.dependencies]` with `default-features = false` and
  only the features used.
