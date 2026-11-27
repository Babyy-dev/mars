# polkit

The authentication agent (INTERFACE 3.5, 2.9). The sheet is `ui/qml/polkit`.

## Acting, and never running PAM by accident

- Only a core that may act (`--allow polkit` on a dev core, or the live profile) connects to
  the system bus, exports the agent and registers. An observing core publishes
  `polkit {agent: "observing"}` and touches nothing.
- PAM runs in polkit's helper. On this machine every conversation that ends without success
  counts toward pam_faillock (three lock the account for 10 minutes, the screen lock included):
  a wrong or empty password, a cancel, a helper killed or a socket closed mid-conversation. So
  an empty or multi-line answer is refused before it reaches the helper, and nothing starts a
  conversation until a ui can show it.
- A test core never reaches the real helper: it refuses to start without `MARS_POLKIT_HELPER`
  (a stand-in program spoken to as the setuid helper is). Tests give it a private system bus
  through `DBUS_SYSTEM_BUS_ADDRESS` with a fake authority and logind.

## polkit facts (polkit 128, from its source)

- `polkit-agent-helper-1` is not setuid here: it is socket-activated at
  `/run/polkit/agent-helper.socket`. libpolkit-agent writes `USER\n` then `COOKIE\n` to the
  socket. When the socket file is missing it spawns `/usr/lib/polkit-1/polkit-agent-helper-1
  USER` and writes `COOKIE\n` on its stdin (older setuid installs); so does the stand-in.
- The helper's lines are `PAM_PROMPT_ECHO_OFF TEXT`, `PAM_PROMPT_ECHO_ON TEXT`,
  `PAM_ERROR_MSG TEXT`, `PAM_TEXT_INFO TEXT`, then `SUCCESS` or `FAILURE`. TEXT is
  `g_strescape`d (C escapes, bytes from 0x7f up as octal), read back as `g_strcompress` does.
  An unknown line, EOF or a read error is a failure, as in libpolkit. An answer is one line.
- Ending a conversation: libpolkit closes the socket, or SIGTERMs a spawned helper; here the
  spawned one is killed on drop (SIGKILL).
- The D-Bus policy lets only polkitd call the agent interface, so callers aren't checked.
- Registration's subject is `unix-session` with logind's session id: the session of core's pid,
  else the user's `Display` session (a user service is in no session). Locale: `LC_MESSAGES`,
  else `LANG`, else `C`. "An agent already exists" (another agent) is retried
  every 30 s, logged once; a new owner of `org.freedesktop.PolicyKit1` (polkitd restarted) is
  registered with again.
- Failure replies `org.freedesktop.PolicyKit1.Error.Cancelled` "The authentication was
  dismissed": that is how polkitd learns it was dismissed (pkexec exits 126).

## Requests (requests.rs)

- Identities: only `unix-user` ones can be authenticated (libpolkit warns "Unsupported identity
  type" for groups and completes false); mine first, else the first. None, or a uid with no
  name (`getent passwd`), is dismissed at once without PAM.
- One `auth` prompt row per request, in arrival order; only the first talks to the helper, the
  others stay `waiting`. Phases: `waiting` (no conversation yet), `starting` (helper running,
  PAM hasn't asked), `asking` (`ask {text, echo}`), `checking` (an answer went in).
- `info` and `error` are one status line: setting one clears the other. An answer
  clears both. A failure after an answer is a wrong password: `failed` rises, `error` says
  "Incorrect password, try again" and a new conversation starts at once. A failure with no answer (PAM gave up, the account is locked, the fingerprint
  timed out) dismisses the request.
- No ui connected (`ui.shown`'s `ui`): requests wait up to 10 s for one, then all are dismissed
  before PAM starts. The ui going mid-conversation gives it 30 s to come back (the row stays
  for its snapshot); after that everything is dismissed, which PAM counts as a failed login,
  logged as an error.
- `message` falls back to "A program needs your permission to continue.";
  `program` is `command_line`, else `program`, else null (pkexec doesn't always send them;
  the action id is `action`); `as_other` is the user's
  name when it isn't mine.
- `requester` is the process in polkitd's `polkit.subject-pid` detail (polkit 128 adds it, with
  `polkit.caller-pid`, to every request): for pkexec, pkexec itself in the terminal's scope; for a
  D-Bus mechanism (udisks, systemd), the client that called it. `action` is the action id, shown
  under the sheet's Details.
