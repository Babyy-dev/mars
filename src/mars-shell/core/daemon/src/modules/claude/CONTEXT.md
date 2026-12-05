# claude: the Claude Code sessions, and going to them

Goldens in `core/goldens/claude.jsonl`.

## How it follows them (no polling)

- inotify on `~/.claude/sessions/` (or `$CLAUDE_CONFIG_DIR/sessions`); a burst is read once,
  40 ms after it starts. The folder is made when missing (Claude Code never run yet), only by a
  core that may act.
- A pidfd per session's process, readable the moment it exits: a crashed session's file stays
  behind, and the session still leaves the list at once.
- The seen times, `$XDG_RUNTIME_DIR/mars-shell/claude-seen.json` (session id -> the status time
  you saw), re-read when it changes. In the dev profile the live shell writes it.
- While `claude` (the panel) or `claude.tooltip` (the pointer resting on the bar's indicator,
  whose tooltip says the times and steps too) is shown: the transcripts of sessions at work
  (their step, at most every 400 ms) and the times every 30 s.

## Facts from Claude Code's files

- `sessions/<pid>.json`: a file without a pid is skipped. One caught
  mid-write (unparsable) keeps the session it was, if it was one. `kind` other than
  `interactive` (`claude -p`, the SDK) and `spare` sessions aren't listed. Times are ms; core divides by 1000 into float seconds (goldens compare them).
- A pid can be reused: the session is alive only while field 22 of `/proc/PID/stat` (start
  time) equals the file's `procStart`.
- The transcript is `projects/FOLDER/<id>.jsonl` (FOLDER: the cwd with every non-alphanumeric
  as `-`), else that file name in any project's folder.
- Only the last 256 KiB of a transcript is read: Claude rewrites the title line every few
  turns, so the latest is near the end. A read of exactly 256 KiB drops its first line even
  when nothing was cut.
- The step: scanning back, the first non-sidechain assistant line with a `tool_use` gives it;
  a user line that isn't a `tool_result` first means "" (your message came after any step).
- The title: your name for the session (`nameSource: user`), else `custom-title`, else
  `ai-title`, else your last message's first line, else "New session" for a fresh one (idle
  within 2 s of starting), else the folder.

## Rules

- String rules as the goldens record them: lengths in code points, whitespace including
  U+001C..U+001F, non-string JSON values as text (lists and objects come out as JSON: tool
  inputs don't hold those where a string is read), truthiness.
- A session already done for 30 min when first noticed counts as seen (not news).
- `asked` counts each change into needing you; `questions` those that are a question.
- List order: asking you (longest waiting first), then finished and unseen, then working, then
  the rest (latest first in each); ties by pid.
- VS Code's icon: its desktop entry's icon, found by every name it has shipped under, then
  `com.visualstudio.code`.

## Acting verbs (`--allow claude`; the dev profile answers `denied`)

- `claude.jump {id}` -> `{found}`. A VS Code session: the window whose
  `[SSH: host]` title names the session's host (none in the title for a local session) showing the chat, else the one used last on the cwd's deepest folder
  that names one, else the only VS Code window. Then `code --open-url vscode://anthropic.claude-
  code/open?session=ID`, only if the running VS Code's `vscode-*-VER4-main.sock` exists in the
  runtime dir (VER4: the first 4 characters of the version in its `product.json`). A terminal: the
  window whose pid is an ancestor of the session's; several: the one whose title holds the
  session's title, else the used last. Not found: `found: false`, nothing focused or started.
  A terminal session of another machine isn't found (its pid isn't here).
- `claude.mark_seen {ids}`: finished sessions get their status time written to the seen file
  (temp file + rename), entries of sessions no longer listed dropped.
- `claude.later`: the pop-up's Later; with no pop-up built it only answers ok.

## Remote-SSH sessions (`remotes.rs`, `link.rs`, `windows.rs`)

- A VS Code window titled `... [SSH: host] ...` runs Claude Code on that host, so its session files
  live there. One `ssh -T -o BatchMode=yes -o ConnectTimeout=15 -o ServerAliveInterval=30 -o
  ServerAliveCountMax=3 HOST "bash -c '<remote_script.sh>'"` per host with such a window; the
  script loops once a second there and sends only changes (`L` block: `S pid starttime body` per
  session file, `-` for a dead process; `T id` block: the transcript's last-title/prompt/step
  lines), ending when stdin closes (the link dropped = killed on drop). Only bash, awk, coreutils.
  `TAIL` in the script is the 256 KiB read size. No password prompts (BatchMode): an unreachable
  host shows nothing and is retried after 10, 30, 60, 120, then every 300 s (a connection that
  delivered anything resets to 10 s; the first retry after a silent failure is 30 s).
- Hosts come from Hyprland's clients (VS Code classes only), looked at 500 ms after the first of a
  burst of `connected`, `openwindow` (VS Code class), `windowtitlev2` (title has `[SSH: ` or the
  window is a known remote one) and `closewindow` (a known remote one). A link stops when its last
  window goes. A host starting with `-` is never passed to ssh.
- A remote session is listed when interactive and not `spare`, and the process start time sent with
  it is non-empty and equals the file's `procStart` (when it has one). Its `Session.host` is the
  host; everything after (unseen, order, `asked`, titles) is the local code. No pidfd, no
  transcript watch: a new remote tail counts as the list changing the first time for a session, then
  only republishes while `claude`/`claude.tooltip` is shown (400 ms settle).
- Only a core that may act (`--allow claude`) opens ssh connections or the window watch: the dev
  profile never connects to anything.
- Tests fake `ssh` and the Hyprland sockets (`tests/claude_act.rs`); never point a test at a real host.

## Keeping the laptop awake (awake.rs)

Files in `$XDG_RUNTIME_DIR/mars-shell` (live; a dev or test core uses `mars-shell/` in its own
dir), scripts read them:

- `claude-busy`: one line while a session on this machine works (a Remote-SSH one doesn't keep
  this laptop up), the text `claude.summary.busy_text` has for that count; gone when none does.
  The lock screen shows it under the clock; mars-idle-sleep and mars-clamshell test for it. Written
  at start too, so a stale file is corrected at once.
- `sleep-due`: left by mars-idle-sleep (hypridle's last step) or mars-clamshell instead of
  sleeping while Claude works. Watched: once due and nothing works here, sleep 60 s later unless
  you came back (hypridle's on-resume removes the file). While due and working, every 30 s: a
  battery at or under Settings > Lock & Sleep's "Warn at" (`idle::starting_battery_levels`, off the runtime: the topic, or settings.toml before it is up; 20% by default) discharging, 3 h held (the file's mtime), or with the lid shut the CPU
  package at 90 °C three checks running, sleeps anyway. Sleeping removes the file and starts
  `mars-sleep`; an observing core only logs it.
- `lid-awake`: the lid toggle (`claude.lid_awake {on}`, shown as `claude.summary.lid_awake`).
  mars-clamshell reads it and removes it when the lid opens.

mars-idle-sleep trusts `claude-busy` only while `mars-core.pid` names a live process.

## The pop-up (`popup.rs`)

- `claude.popup` `{rows: [ids], summary, seq}`: the sessions that started asking (permission or
  question) since the core started, each ask once: an ask is (id, status time). `seq` counts
  arrivals (the ui's Clawd waves on a new one). A finished turn gets none (the bar hops).
- Not put up when the Claude panel is open (it lists them), when the chat is in front of you
  (VS Code: the focused window's active tab is its chat; a terminal: its window has focus), or
  over anything fullscreen. Asks already waiting at start are left to the bar.
- `claude.later` and the panel opening clear the card; a jump that finds the window takes that
  row off. Clawd stays orange until answered either way.
- Its quieter drops Claude Code's own notification ("Claude needs your permission/input", from
  Ghostty or VS Code) when you already know of that kind of session's ask: on the card, or in
  front of you. Over fullscreen it stays (the center's call). A Claude asking note with no
  known ask yet is a maybe: the status file can land just after it.
