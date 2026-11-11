# mars-dictate: plan

Hold the Copilot key and talk; let go and the text appears where you're typing, already
cleaned: no "um", self-corrections applied ("five, sorry, six" → "six"), spoken lists as
lists. Everything runs on this laptop's GPU; nothing leaves the machine.

Status (2026-11-11):
- Built: steps 1, 2 and 4 below (daemon, speech to text, cleanup, typing, install.sh,
  setup.sh, the service, the keyd change and the binds).
- The live engine (session.py) works on the dictation while you talk:
  - It cuts at real pauses in the audio. The recognizer's word timings were tried first:
    too rough, they clipped and doubled words.
  - Each finished sentence is cleaned in the background as soon as it's done.
  - Corrections and lists that cross a pause are joined back to what they belong to.
  - Fillers are removed by rule.
  - The check compares sentence by sentence: up to 2 harmless word swaps are allowed; cut
    clauses and added text (an answer) are not.
  - When the key comes up, only the last sentence is left: ~0.1 s, or ~1 s if it has a
    correction in it.
- Live text, in fields that take input-method text:
  - Finished sentences are typed while you talk, all but the last (a correction can still
    reach that one).
  - The sentence in progress shows as preedit, through mars-caret's new verbs `\1now` and
    `\1preedit`.
  - Other apps get everything typed at key up by wtype. Their live text would need the
    indicator (`indicator.live()`).
- Memory (measured: speech to text ~1.0–1.3 GB, cleanup 2.3 GB; before shrinking 1.9 and
  3.4 GB):
  - Shrunk (2026-11-11): the speech encoder's weights are 8-bit (quantize.py, OpenVINO
    only; identical transcripts on 10 clips, a bit faster). Cleanup runs text-only with our
    own loop instead of VLMPipeline: no vision models, and the word table read on the
    CPU from the file (mmap). Same 14/14; cleanup loads in ~2 s (was 5.7–8.8 s). The 2B
    model was tried again: 9/14, still not good enough.
  - Speech to text loads at start and goes after 30 minutes with no dictation and no
    lyrics sync (hear); a key press brings it back in ~1.5–3 s, while you talk.
  - Cleanup loads once a correction or list word is heard (~5–10 s, while you talk; a
    correction at the very end waits for it) and goes after 3 idle minutes (it reloads in ~2 s). Plain
    dictation never loads it.
  - OpenVINO's usage reporting is opted out (install.sh).
  - A watcher drops cleanup below 12% of RAM free, everything below 6%, and reloads above
    20%. Tested with simulated readings, not with a real game yet.
- Apps that don't take input-method text get a paste (clipboard restored, marked
  sensitive so cliphist skips it). Key-by-key typing is the last resort.
- The live text only grows: it shows the words two passes agree on (punctuation and capitals
  aside), a word goes only once two passes agree on another, and fillers never show. Words
  change on screen only for a correction, a list, or a word heard differently. The log line
  has the slowest pass (the live text lags by about that).
- The personal word list (`words.py`, `~/.local/share/mars-dictate/words.tsv`, per person):
  - What the recognizer gets wrong and what was meant ("Rhea" → "Judy"), applied to all it
    hears, before cleanup (and again after, in case the cleanup respelled one).
  - Learned from fixes: for 60 s after a dictation typed into a field, the daemon reads the
    text around the cursor (mars-caret's `\1around`, never for password fields) and compares
    it with what it typed. A short swap that sounds like what was heard is learned, with a
    notification and Undo. Not learned: numbers, negations, rewrites, and swaps between two
    everyday words ("there" → "their", "Tuesday" → "Friday"), which depend on the sentence.
  - VS Code and other Electron apps don't send the text around the cursor (checked), so
    there: fix the word, select the fix, Ctrl+Alt + the key. The selection (the primary
    selection, not the clipboard) is matched by sound to a word in the last dictation.
  - By hand: `mars-dictate words`, `words add HEARD MEANT`, `words forget HEARD`.
  - Steering (asr.Steer): the decoder leans toward the list's names, acronyms and file
    names (a capital, a digit or a symbol), so it hears them right in the first place,
    new mishearings included. A piece starting one gets +4 log-probability, one going on
    with it +8; only when a heard word sounds like one (else no extra cost). It decodes
    twice and keeps a steered word only where it came out whole, so a half-steered word
    ("Hypoland") falls back to what was heard. Tuned on the bench recordings: "hypoland" →
    "Hyprland", nothing else changed; ~+50–150 ms on the passes it runs. Not yet tried on
    the user's voice with "Judy".
  - Electron apps (VS Code, Ferdium) don't let the fix be seen: no surrounding text over
    text-input v1 or v3, and accessibility (which can read them) cost VS Code 69% of a core
    at rest (15% without). There: steering, plus `words add` by hand.
- Hands-free: double-tap the key and it listens until the next press (which types it) or
  Esc (which drops it). Esc is bound only while a dictation is on (`hyprctl eval hl.bind`,
  then `hl.unbind`), so it stays the app's otherwise; a daemon that died with it bound frees
  it on its next start.
- Ctrl + the key types the last dictation again where you are now (it went to the wrong
  window, or got lost). Only one that typed something counts; kept in memory, never on disk.
- Snippets (`snippets.py`, `~/.local/share/mars-dictate/snippets.tsv`, per person): say a
  phrase as a sentence on its own ("My email.") and its text goes in instead.
  `mars-dictate snippets`, `snippets add PHRASE TEXT`, `snippets forget PHRASE`.
- The indicator is its own pill in mars-shell (`panels/dictate`, first version 2026-11-11):
  the voice scrolling by as bars (the real mic level above the room's learned noise
  floor: this laptop's mic sits at ~-32 dB in a quiet room, so a fixed floor had the bars
  dancing to nothing), the words so far after them, a glow hugging the pill that swells
  with the voice; dimmed dots while the speech model loads; hands-free
  widens it with a stop mark; a ripple while writing; a check when the text is in.
  The settings' "Show the pill" off goes back to the OSD stand-in.
- A word learned from a fix shows in the pill: "Learned “Judy”" with Undo (the OSD stand-in:
  a notification, which can take a click).
- History (`history.py`, `~/.local/share/mars-dictate/history.jsonl`, 0600): every dictation
  that typed something, with the app it went to, kept 7 days (decided 2026-11-12: on disk,
  so it outlives a restart). Switched off in the settings, nothing new is kept. The journal
  still has timings only.
- Settings (`settings.py`, `~/.local/share/mars-dictate/settings.json`): type as you talk,
  hands-free, the cleanup model, learning, the pill, history, how soon speech to text
  unloads. Read again when the file changes, as are words.tsv and snippets.tsv: no restart.
- The Dictation window (mars-shell `panels/dictate/window.py`, a normal window; the
  launcher's "Dictation", or `mars-dictate settings`): History (click to copy, delete,
  clear), Words and Snippets (add, remove), Settings. It reads and writes the files above
  directly (its `store.py`).
- Spacing between dictations (2026-11-12; before, a second dictation stuck to the first:
  "there.How"). When the key goes down, the field's text before the cursor is read
  (mars-caret's `\1around` with its cursor offset): a space goes before the first words
  after a word or sentence, none at the start of the field or a line, after a space or an
  opening bracket or quote, or when the dictation starts with punctuation. Where it can't
  be seen (VS Code and other Electron apps, terminals, pasting), the dictation gets a space
  after it instead. Ctrl + the key (again) does the same.
- Spoken commands (`commands.py`, 2026-11-12): "new line", "next line", "new paragraph",
  "comma", "full stop", "period", "question mark", "exclamation mark/point", "colon",
  "semicolon". Only where they look like commands: not after "a", "the", "my", "on",
  "add", "insert"... nor before "of", "separated", "character"... ("add a new line",
  "comma separated", "a period of"), and "period" only where a sentence ends ("the trial
  period ended" stays). The recognizer's own punctuation around a command is taken in
  ("eggs, comma milk" → "eggs, milk"). Done after cleanup, so the model never sees a line
  break. The pill shows a line break as ↵. VS Code drops a line break sent as input-method
  text (tried 2026-11-12), so where the field can't be seen it goes as Shift+Enter (Enter
  alone would send a chat message); terminals keep the plain line break. Cases in `tests/commands.txt` (exact, no model;
  `mars-dictate cases` runs them first), checked on synthesized speech through the live path.
- Other sound lowered while you talk (`lower.py`, 2026-11-12), only when it plays out loud:
  the mic hears speakers, and a podcast's words would be written down as yours. Out loud
  or not is mars-shell's `audio_endpoints.icon_of`/`out_loud`, the Sound panel's icon
  logic (loaded from its file): the laptop speaker, HDMI and Bluetooth speakers are, the
  headphone jack and Bluetooth headphones/headsets aren't, a device that doesn't say is.
  Each app goes to 0.4 of its own level (never the output's, so no volume OSD), after
  0.3 s held (a tap never dips), and fades back at key up; an app whose level you changed
  meanwhile keeps yours. Apps make new streams as they go (Zen: one per song), so while
  the key is held pw-mon (silent until something's added) wakes a scan that lowers new
  ones too. WirePlumber remembers each app's level and gives it to the app's next stream,
  so a stream that ended while lowered leaves its app remembered low: the app's next
  stream is put back to its level when it appears (taken as already lowered if that's
  during a dictation). Checked on silent test streams: a song change, a song ending, a
  daemon dying mid-dictation (its state, ~/.local/share/mars-dictate/lowered.json, is put
  back on the next start). Setting "lower": On speakers (default) / Always / Never.
- Simple corrections go by rule (cleanup.fix_simple): a number, day or month swapped for
  another of the same kind ("30 GB, sorry, 20 GB"), unit carried over. No model, no load
  wait. The model gets only a correction's sentence and the one before (windows), not the
  whole unit: in a 17 s paragraph it had missed "30 GB, sorry, 20 GB" and took 3 s.
- Test: `mars-dictate cases` (48/48 commands and spacing, 14/14 cleanup) and `mars-dictate file some.wav`. The daemon logs its
  timings (not the text) to `journalctl --user -u mars-dictate`.

## What was measured (2026-11-10/11, this laptop, Arc GPU through OpenVINO)

| Step | Model | Time |
|---|---|---|
| Speech to text | Parakeet TDT 0.6B v3 (8-bit encoder on GPU, int8 decoder on CPU) | 40–90 ms for 4–12 s of speech |
| Cleanup | Qwen3.5-4B int4 (GPU, openvino-genai) | first word ~300 ms, done 0.5–1.3 s |
| Load, from the compiled cache | both, in parallel | ~2.6 s (first ever compile: ~40 s) |

- The GPU spends ~1 s on each input length it hasn't seen yet. Pad the features to 2 s steps
  and warm each step once at load.
- The 2B cleanup model got only 6–7 of 10 harder sentences right; the 4B got 10/10.
- The NPU works (with intel-npu-driver and the `render` group), but it's no faster and uses
  no less energy (~0.4 J per transcription either way). It isn't used.

Prototype and models: `~/.cache/mars-dictate-bench` (`try`, `try.py`, `cleanup_bench.py`).

## How a dictation goes

1. **Copilot key down.** keyd turns it into F24, and Hyprland runs `mars-dictate start`. The
   daemon starts recording at once through `pw-record`. The pill appears with a live mic
   level. If the models aren't loaded (first use, or after being idle), they start loading
   now, while you talk.
2. **Key up.** `mars-dictate stop`. The pill shows "working".
3. **Speech to text** (~60–90 ms).
4. **Cleanup only when there's something to clean.** That means a correction cue ("sorry",
   "actually", "I mean", "no wait", "scratch that"), a filler ("um", "uh") or a spoken list.
   Otherwise the transcript goes in as it is: the recognizer already punctuates.
   - The cleaned text goes through the deletion check (`unexplained()` in the prototype).
     Cleanup may remove fillers, list words and words near a correction. If anything else
     is missing, the raw transcript is used instead.
   - The recognizer often splits a correction into two sentences ("five? Sorry, six").
     `rejoin()` puts it back into one clause first, or the model reads it as an apology.
5. **Typing.** The text is committed into the focused text field through mars-caret's socket
   (input-method commit: no clipboard, nothing in clipboard history, full Unicode). If no
   text field takes it, `wtype` types it instead.
6. The pill leaves. After N minutes idle (default 10) the models unload. The daemon itself
   stays resident and small.

Esc while dictating cancels: nothing is typed. A tap shorter than ~300 ms is no dictation; a
second press within 0.4 s of it starts hands-free.

## Pieces

**`projects/mars-dictate/`** (Python package `mars_dictate`, run from its own venv):
- `daemon.py`: socket `$XDG_RUNTIME_DIR/mars-dictate.sock` (datagrams: `start`, `stop`,
  `cancel`, `again`, `learn`, `hear`). Loads models on demand, unloads when idle. Single
  instance via the socket.
- `settings.py`, `history.py`: the user's choices and the history (above).
- `audio.py`: `pw-record` to a pipe, 16 kHz mono. Computes the level for the pill (~30 Hz)
  and checks whether the mic is muted (the pill says so instead of listening to silence).
- `asr.py`: Parakeet with the OpenVINO encoder, the size-step padding and warm-up (from the
  prototype's `OvEncoder` and `load_asr`).
- `hear.py`: hearing for another program: a recording in, each word and when it was said or
  sung out. The daemon serves it ("hear ID PATH" on its socket, answered to the sender) with
  the speech to text it keeps loaded anyway; mars-shell syncs a song's lyrics with it.
- `cleanup.py`: the prompt and few-shot examples, `rejoin()`, the cue gate and
  `unexplained()`, all from the prototype.
- `typing.py`: mars-caret commit (its buffer is 4096 bytes: longer text goes in chunks),
  then `wtype` as the fallback.
- `requirements.txt`: exact pins (openvino, openvino-genai, openvino-tokenizers,
  onnxruntime, numpy). Parakeet's decoding is our own (asr.py), not a library.
- `install.sh`, run by setup.sh:
  - Builds the venv at `~/.local/share/mars-dictate/venv` when requirements.txt or the
    system Python version changed; a new Python breaks a venv.
  - Downloads the models into `~/.local/share/mars-dictate/models` (~5 GB, checked) and
    converts the encoder to 8-bit weights (quantize.py).
  - Compiles both models once, so the first real use doesn't wait ~40 s.
  - Runs detached and notifies when ready; the setup run doesn't wait on a 5 GB download.
- `tests/cases.txt` plus a check script: the cleanup sentences (corrections, real apologies,
  lists, requests it must not answer) with what must come out. Every prompt change runs
  against it.

**`mars/.local/share/mars/bin/mars-dictate`**: the launcher. It finds the repo like the other
bin scripts and runs the venv's Python. `start`/`stop`/`cancel` only send a datagram
(stdlib-only, so the key press isn't held up by imports).

**`mars/.config/systemd/user/mars-dictate.service`**: the daemon, on the mars-power-daemon
template (Restart=always, graphical-session).

**mars-shell panel `dictate`** (`panels/dictate/`): the pill.
- On the OSD pill's pattern: a bottom-centre layer window, `.glass.pill`, `Presence` in and
  out, one `Ticker`. In PRELOAD, so the first show is instant. Never takes the keyboard or
  the pointer.
- States: loading, listening, hands-free, working, done, and messages (muted, failed,
  nothing-yet, learned). The package docstring describes each.
- Driven by `indicator.py`: one datagram per message straight to mars-shell's socket
  (`send dictate state|level|live|learned|done|hide`), the level every 32 ms. No subprocess.
- The level follower is `shared/spring.Envelope` (attack/release, the VOICE and AURA
  feels); theme icons go through `shared/icons.SymbolicIcons` (the OSD uses it too).
- Cost: ~1.8 ms of CPU per frame while it shows (measured on a 60 Hz test output).
- The words in the pill are `Session.said()`: units plus the steady words, the ones the
  field gets, so they only grow. Sent only when they change.
- "Learned a word" with Undo: the pill's input region is the pill alone, and only while it
  shows that; elsewhere clicks go through.

**mars-shell panel `dictation`** (`panels/dictate/window.py`, `store.py`): the Dictation
window above, in `shared/window.app_window()` (a normal window; windows.lua floats it by
its title, "Dictation").

**Hyprland** (`bindings/dictate.lua`): `F24` press → `mars-dictate start`; `F24` release →
`mars-dictate stop` (`release = true, transparent = true, ignore_mods = true`: pressing
another key while holding it would otherwise shadow the release, and the dictation would
keep listening).
`windows.lua`: add the `mars-dictate` layer to the mars-shell fade list.

**keyd** (`root/etc/keyd/default.conf`): `leftshift+leftmeta+f23 = f24` instead of
`rightcontrol`. The Copilot key stops being a Right Ctrl.

**packages.txt**:
- `intel-compute-runtime ocl-icd`: the GPU runtime OpenVINO needs (installed here, not listed).
- `wtype`: already used by the clipboard and emoji panels, but not listed.
- `pw-record` comes with `pipewire`, already pulled in by wireplumber.

**setup.sh**:
- Run `projects/mars-dictate/install.sh` detached (like mars-lockcanvas) behind
  `changed mars-dictate projects/mars-dictate/requirements.txt ...`.
- Add `mars-dictate.service` to the `enable --now` and `try-restart` lists.
- Gitignore nothing new in the repo: the venv and models live outside it.

## Judy's laptop

- Same path as everything else: `git pull` + SUPER+SHIFT+R.
- She gets the ~5 GB download in the background, and the Copilot key change.
- While the models are loaded they use ~3.7 GB of RAM (speech to text alone ~1–1.3 GB). Check how much RAM her laptop has
  before shipping; this one has 30 GB.

## Order

1. The daemon, speech to text and typing, with no cleanup and no pill. Test it in a terminal
   and in GTK, Electron and browser text fields.
2. Cleanup, with the gate, `rejoin()`, the deletion check and the test cases.
3. The pill and the shared level widget, the Hyprland binds and the keyd change.
4. install.sh, packages.txt, setup.sh and the service. Test from a fresh `~/.local/share` the
   way her laptop will run it.
5. Later: learning corrections (a personal word list used for the recognizer's spelling and
   in the cleanup prompt, plus a "fix last dictation" key that learns from your edit),
   per-app tone, and a quick double-tap to keep it listening hands-free.

## Open risks

- **Apps without text-input** (X11 apps, some Electron builds): they get `wtype`, which works
  for plain text.
- **Short dictations right after an idle unload** wait for the load (~2.6 s). If that annoys,
  make the idle timeout longer or keep the models loaded all the time.
- **openvino-genai and openvino must be the exact same version.** Pinned together in
  requirements.txt; the AUR package lags behind Arch's openvino, which is why there's a venv.
- **The few-shot prompt is fragile.** Changes go through `tests/cases.txt`, never straight in.
