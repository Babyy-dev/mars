# qml/polkit

The password sheet, for polkit and for gnome-keyring. Core's sides are the `polkit` and `keyring`
modules (`core/daemon/src/modules/{polkit,keyring}/CONTEXT.md`): the sheet shows the first
`auth` row of `prompts` and answers with `prompt.answer` / `prompt.cancel`. `source: "keyring"`
marks a keyring row.

- Main.qml follows `prompts` and opens the slot when an `auth` row appears; the sheet closes
  itself once no `auth` row is left. A second request waits in core, so the sheet goes straight
  on to it without closing.
- Who is asking leads (`AppBadge`): the row's `requester` app icon in the badge's place, a small
  key (keyring) or shield (admin) badge on its corner, and a headline with its name ("Chromium wants
  to unlock the “login” keyring", "Chromium wants to create a keyring" or "… change the password
  of a keyring" by core's `purpose`, "Ghostty wants administrator access"). An app with no icon: the
  apps glyph. No app (a script, a service): a terminal badge and the process name. No requester: the lock badge and the old
  headline. Process, pid, command and the polkit action or keyring sit folded under Details
  (closed again for each new request).
- Placeholders, all here: a keyring's is "Login password" for the keyring named `login` (PAM
  unlocks that one by name with the login password, so it is that password), "Passphrase" for
  any other, "New password" when one is being made; polkit's is PAM's prompt when it asks
  something other than a password, else "Your password", or "Password for USER" when polkit asks
  for another user (`as_other`).
- Keyring extras: `ask.new` shows a confirm field and holds the answer until both match;
  `confirm: true` hides the field (Enter answers yes); `choice` is a CheckLine sent as `chosen`;
  `continue`/`cancel` relabel the buttons.
- No click outside: a click on the frost does nothing (`Sheet.backdropCloses`).
  Escape and Cancel send `prompt.cancel`; the sheet closes when core takes the row away.
- The field is enabled only while the row is `asking`, and the main button only with text in it:
  an empty password is a failed login to PAM (faillock). Core refuses one too. A new keyring
  password may be empty, but only a click on the main button sends it (Enter in the fields
  doesn't), and gnome-keyring's "store unencrypted?" confirm that follows (core's `blank_confirm`) is asked like
  `askBeforeDestroying`: Cancel is primary and takes the keyboard (Enter keeps), Continue is red.
- A rising `failed` on the same row shakes the card (WOBBLE, `Tokens.shakeKick` px/s); the red
  error stays until the next answer.
- The status line is one line: "Checking…" while checking, else a mismatch, core's `error`
  (red) or `info` (fingerprint texts come here).
- `ask.echo` is honoured (shown as typed).
- `send polkit preview` shows the sheet with a preview request (Ghostty running pkexec) and no
  row behind it; it never reaches core, so nothing can be answered.
