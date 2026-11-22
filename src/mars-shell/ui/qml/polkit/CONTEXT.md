# qml/polkit

The password sheet; `src/mars-legacy/mars_shell/panels/polkit/panel.py` is the spec. Core's side
is the `polkit` module (`core/daemon/src/modules/polkit/CONTEXT.md`): the sheet shows the first
`auth` row of `prompts` and answers with `prompt.answer` / `prompt.cancel`.

- Main.qml follows `prompts` and opens the slot when an `auth` row appears; the sheet closes
  itself once no `auth` row is left. A second request waits in core, so the sheet goes straight
  on to it without closing (the Python's `next()`).
- No click outside: a click on the frost does nothing (`Sheet.backdropCloses`), as today.
  Escape and Cancel send `prompt.cancel`; the sheet closes when core takes the row away.
- The field is enabled only while the row is `asking`, and Authenticate only with text in it:
  an empty password is a failed login to PAM (faillock). Core refuses one too.
- A rising `failed` on the same row shakes the card (WOBBLE, `Tokens.shakeKick` px/s); the red
  "Incorrect password, try again" stays until the next answer, as in the Python.
- The status line is one line, as the Python's label: "Checking…" while checking, else
  core's `error` (red), `info` (fingerprint texts come here), or "as USER".
- `ask.echo` is honoured (shown as typed): the Python always masked it.
- `send polkit preview` shows the sheet with the Python's preview text and no row behind it;
  it never reaches core, so nothing can be answered.
