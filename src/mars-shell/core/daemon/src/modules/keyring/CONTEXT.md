# keyring

gnome-keyring's password prompter (INTERFACE 3.5a). gnome-keyring keeps the Secret Service
(apps' saved passwords); when a keyring is locked it asks a prompter, found by the bus name
`org.gnome.keyring.SystemPrompter`, to ask the user. gcr's `gcr-prompter` (a GTK window) was
that prompter; core takes the name so the shell's own password sheet (`ui/qml/polkit`) asks
instead, with the app's name on it.

## gcr's prompter protocol (gcr 4.4, gcr/gcr-system-prompter.c, gcr/gcr-system-prompt.c)

- An internal interface (`org.gnome.keyring.internal.Prompter` at `/org/gnome/keyring/Prompter`,
  callbacks on `org.gnome.keyring.internal.Prompter.Callback` at the client's path). The client
  is gnome-keyring itself, not the app.
- `BeginPrompting(callback)` returns at once; the prompter calls `PromptReady("", {}, exchange)`
  on the callback when it is free (one prompt at a time, the rest queue). Then
  `PerformPrompt(callback, "password"|"confirm", changed properties, exchange)`, answered later by
  `PromptReady("yes"|"no", changed properties, exchange)`. A wrong password comes back as another
  `PerformPrompt` with a `warning` property. `StopPrompting(callback)` ends it; the prompter
  answers `PromptDone()`.
- Properties arrive as changes only, so they add up per prompt: `title`, `message`,
  `description`, `warning`, `choice-label`/`choice-chosen` (the "unlock automatically" line),
  `password-new` (a new keyring: the sheet asks twice), `continue-label`, `cancel-label`.
- Properties going back in `PromptReady` are a variant inside the `a{sv}` variant: the client
  unwraps one more level (`g_variant_get_variant`, gcr-system-prompt.c `update_properties_from_iter`)
  and keeps NULL for a plain value, while the `PerformPrompt` dict coming in is plain. A password
  answer carries `password-strength` (0 empty, 1 otherwise, as gcr-prompt.c documents it):
  gnome-keyring creating a keyring reads strength 0 as a blank password and asks "Store passwords
  unencrypted?" (gkd-secret-create.c `on_prompt_password_complete`).
- A row's `purpose` (unlock, create, change) comes from the protocol, not from the translated
  texts: `password-new` asks for a new password both when creating and when changing
  (gkd-secret-create.c, gkd-secret-change.c), and only a change first asks the old password in
  the same prompt, so that first step reads as an unlock. A prompt that asks for a new password
  again after one was answered, with no warning (not a retry), has begun a new flow and is a
  create; a new password asked again after the "store unencrypted?" confirm was declined is the
  same flow. An empty new password is allowed, as gcr's own dialog allows it; gnome-keyring
  answers with its "store unencrypted?" confirm, which the row marks `blank_confirm` (the last
  password answer was an empty new one), so the sheet can ask it like a destructive choice
  without reading the translated text. An empty unlock password is still refused.
- The client's `PromptReady` handler returns before it acts, so awaiting it in the loop can't
  deadlock against its next `PerformPrompt`.

## The secret exchange (gcr/gcr-secret-exchange.c, egg/egg-dh.c)

The password never crosses the bus in clear. `[sx-aes-1]` GKeyFile text with base64 fields:
our `public` goes in the first `PromptReady`; gnome-keyring's comes with `PerformPrompt`. DH over
RFC 3526's 1536-bit group (generator 2); the shared secret is left-padded to the prime's 192
bytes (gcrypt's egg-dh does, and gnome-keyring links gcrypt), then HKDF-SHA256 with no salt and
no info gives a 16-byte AES-128-CBC key; the password is PKCS#7-padded with a fresh 16-byte `iv`.
A reply with no secret (confirm, cancel) carries `public` alone. Randomness is the kernel's
(`getrandom`), never fastrand.

## Naming the app and the keyring

gnome-keyring's prompt texts never say who asked, and the login keyring's are different texts
("The login keyring did not get unlocked when you logged into your computer"), translated. So a
monitor connection (`BecomeMonitor` with two match rules, so it wakes only for them) watches
`Secret.Service.Unlock` (its `ao` names the collection: `…/collection/login` → `login`) and
`Secret.Prompt.Prompt` (the app showing the prompt). This is a guess by time, not a link:
gnome-keyring passes nothing from the app's call to the prompter. A call names a prompt when it
was seen up to 3 s before the prompt began, or arrives within 3 s after (the monitor and the
prompter are two sockets, so either can be read first). Two apps unlocking at once could swap
names; nothing better exists. Without the monitor (a bus refusing it) prompts still work,
nameless.

## Life

- Acts only where it may (the live profile, `--allow keyring`): it owns real names on whatever
  session bus it has, so a dev core with `--allow keyring` takes the prompter from the live one.
- Names asked for with replace + allow replacement, queued: one held by `gcr-prompter` (it
  allows no replacement) comes to core when that exits. `mars/.local/share/dbus-1/services`
  shadows gcr's activation file, so a prompt while core is down starts mars-core.service, not
  gcr-prompter.
- gnome-keyring checks the password itself; nothing here touches PAM or faillock, so tests run
  against a real `gnome-keyring-daemon` on a private bus (`tests/keyring.rs`).
- `BeginPrompting` is taken only from gnome-keyring: the caller's pid
  (`GetConnectionUnixProcessID`) must have `/proc/PID/exe` resolve to the root-owned install path
  `/usr/bin/gnome-keyring-daemon`, not merely a binary of that basename — a same-user attacker,
  the whole threat here, could otherwise run a copy named `gnome-keyring-daemon` and pass. Any
  session-bus peer can reach the interface, and without this gate one could begin a prompt with
  its own text and have core encrypt the typed password back to its key — the login keyring's
  password is the login password. `PerformPrompt`/`StopPrompting` need no check: they match an
  `Active`/`waiting` whose caller the `Begin` gate already cleared.
- The gate answers in the method itself: a refused `BeginPrompting` gets an `AccessDenied` error,
  the way gcr's own prompter refuses a begin (`prompter_method_begin_prompting` returns an error).
  The client's open then fails at once (gcr-system-prompt.c `on_prompter_begin_prompting`) instead
  of waiting for a `PromptReady` that never comes. Any other caller is gcr's own client library:
  pinentry-gnome3 opens a test prompt first and, refused, falls back to curses, which fails
  under gpg-agent with no terminal. So GnuPG doesn't use gnome3 here: `/usr/bin/pinentry` sources
  `/etc/pinentry/preexec` (root/etc/pinentry/preexec), which runs pinentry-qt (then gtk) on a
  screen; a user's own preexec or `pinentry-program` still wins.
- An accepted `BeginPrompting` is passed on before its reply is sent, and `PromptReady` usually
  follows a bus round trip later (the caller's name watch; zbus skips it while the same match is
  still registered), so the reply comes first in practice but not by construction: gcr's client
  drops a `PromptReady` that comes before its open is pending. Its `StopPrompting` comes only after
  that reply (`begun_prompting`), so a stop never overtakes its begin.
- A prompt still `Readied` 10 s after `PromptReady` is dropped (`READIED_FOR`). gnome-keyring asks
  within milliseconds; one that never does was dismissed while its begin was in flight (gcr then
  unregisters the callback without `StopPrompting`), or lost its `PromptReady` as above. Without
  this it would hold `active` and queue every later prompt behind it.
- The gate does not close a separate hole: core asks for `SystemPrompter` with `AllowReplacement`
  (so a dev core can take the prompter from the live one), so any peer can `ReplaceExisting` and
  become the prompter itself, bypassing the gate. Closing that means giving up dev-core takeover,
  so it is a deliberate, documented residual, not fixed here.
- Calls to gnome-keyring's callback (`PromptReady`, `PromptDone`) are sent with no reply
  expected, as gcr's prompter can afford to: the client's handlers return at once. Whether the
  client is still there is followed by its name instead (`NameOwnerChanged` for its unique name,
  per active prompt): when it goes, the row goes and the next prompt starts.
- Cancel answers "no" and takes the row away; the prompt stays active until gnome-keyring's
  `StopPrompting` (or its leaving).
