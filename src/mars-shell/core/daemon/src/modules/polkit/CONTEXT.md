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

## Requests (requests.rs, request.rs, talk.rs)

- Identities: only `unix-user` ones can be authenticated (libpolkit warns "Unsupported identity
  type" for groups and completes false); mine first, else the first. None, or a uid with no
  name (`getent passwd`), is dismissed at once without PAM.
- One `auth` prompt row per request, in arrival order; only the first talks to the helper, the
  others stay `waiting`. Phases: `waiting` (no conversation yet), `starting` (helper running,
  PAM hasn't asked), `touching` (below), `asking` (`ask {text, echo}`), `checking` (an answer
  went in).
- `info` and `error` are one status line: setting one clears the other. An answer
  clears both. A failure after an answer is a wrong password: `failed` rises, `error` says
  "Incorrect password, try again" and a new conversation starts (after an offer of the touch
  when the request may take one, below). A failure with no answer (PAM gave up, the account is
  locked) dismisses the request.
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

## Fingerprint step (`touching`)

With Settings > Fingerprint's administrator prompts switch on, `/etc/pam.d/polkit-1` is Mars's
stack (`root/etc/mars/fingerprint`, which explains it line by line). It fails closed: pam_fprintd
runs only when the gate takes a fresh one-shot flag the root side wrote for us just before; every
other way (no flag, the gate missing or failing, pam_fprintd missing or giving up) reaches the
guard line, which asks the password. A touch that matches passes pam_faillock `authsucc` (clearing
earlier failed logins) and ends the stack. The flag holds the asker's pid and pidfd id and the
CLOCK_BOOTTIME second it was written (the gate ages it by `/proc/uptime`, the same clock, so a
wall-clock step never stretches it, and refuses one from the future); the gate
reads its helper unit's name from its own cgroup (`polkit-agent-helper@NR-COOKIE-PID_PIDFDID-UID`,
systemd's name for the connection, so the peer that opened the conversation) and takes the flag
only when they match. So any other agent, a tty agent in an ssh session say, gets a plain password
prompt even while our offer is fresh; an offer of its own is given only to a process in the
user's manager or graphical session scope while that session is active and local at the seat.

- Offer: before opening a conversation that may take a touch, the request asks
  `fingerprint::offer_touch()` off the serving task and opens the conversation when the answer
  (`Offered`) comes back, whatever it is: a refusal or a socket that doesn't answer within 4 s
  just means the password, and the request asks no offer again (its wrong-password retries
  included). The root side removes the uid's flag whenever it refuses `offer-touch`, so a refusal
  also withdraws any earlier offer. The offer reads the switch first and never touches the socket
  while it is off or not set up. No offer is asked while locked, after ten misses in a row, for a request
  whose user isn't mine (the flag is the caller's uid), or once Use Password was picked for that
  request (its wrong-password retries included). `offering` stays set until the answer comes, even
  when its request ended meanwhile, so no conversation opens while an offer is in flight.
- Unused offers: the flag is bound to our pid, so any later conversation of ours could take a
  granted offer its request never used (the request was cancelled while offering, the lock came
  while it was in flight, preauth stopped its conversation before the gate). Each granted offer
  sets `unused_offer_until` (12 s: the gate's 10 s on whole seconds, plus margin) and the announce
  clears it; until then a conversation of ours that would open without an offer of its own waits
  (`wake_at`, one timer only while a request waits), a refused or timed-out offer included (a
  timed-out one may never have reached the root side, so its withdraw can't be counted on), while
  one that asks a fresh offer goes on (the new flag replaces the old). A request whose user isn't
  mine doesn't wait: the gate refuses it anyway (the helper unit's uid is ours, PAM_USER's isn't). An offer answered after the lock came opens no conversation: the
  request loses its touch and opens as a password prompt once the old offer is stale. No
  `withdraw-offer` verb: it would be a second root call racing the gate, and pid binding plus this
  wait already keep the offer to the conversation it was asked for.
- The gate announces with PAM_TEXT_INFO `mars-fingerprint` as it takes the flag, never shown. An
  INFO next is pam_fprintd's first (sent only once its verify started): `touching`. A prompt next
  means the reader was unavailable (none, no prints, still claimed by an abandoned helper): a
  plain password ask. pam_fprintd can't run without the announce: they are one stack path.
- In `touching` every PAM_ERROR_MSG is a miss (`touch.misses`, "Try again") and no pam_fprintd
  text is shown: its retry hints (finger not centred, swipe too short) are error lines too, and
  the texts are localized, so a no-match can't be told from a hint. The prompt that ends it comes
  in the same conversation; the line before it says why: ERROR, the tries ran out; INFO, it timed
  out.
- `prompt.password` abandons this conversation and opens another for the same cookie with no
  offer, so the gate finds no flag and the guard asks: polkitd allows any number of conversations
  per cookie until the agent replies. Nothing can stop pam_fprintd in the abandoned helper; it
  keeps the reader's claim until its tries end. So the abandoned conversation (`abandoned`, with
  its request's prompt) keeps its read side and drops its write side: the helper's lines are read
  and dropped, its guard then reads EOF and the stack dies there (no failed login), and the helper
  closing the socket (EOF) is when the step is over. No timer: a step holds as long as it really
  runs. A newer abandoned step replaces an older one: it reached touching, so the older's
  pam_fprintd had already let the reader go. A spawned helper (no socket) is kept the same way and
  killed only once it closed its stdout.
- That abandoned helper can still match a late touch and tell polkitd directly; polkitd then
  waits for our reply. Any cancel (`prompt.cancel`, CancelAuthentication, the ui-gone give-up)
  must therefore answer `Error.Cancelled`, which makes polkitd ignore the match; a plain return
  would grant it. A request that ends while its password conversation is open is answered once,
  as any other.
- Locked: one view, the serving task's `UiView` (`ui.shown` holding `lock`/`unlock`, or the
  `session` topic's `locked`/`sleeping`; both topics followed, so the shown surface counts before
  the session module republishes). The lock screen's own verify gets AlreadyInUse while a helper
  holds the reader and retries quietly, so a touch meant to unlock would approve a root action.
  So while locked no offer is asked and conversations open straight away as password prompts
  (after any unused offer went stale, above); the lock arriving while the front request's step is
  announced, touching or abandoned and still running ends it with `Error.Cancelled`; and an
  announce heard while locked ends it the same way. A match while locked never approves. Mars
  sets no logind LockedHint, so the root side can't see this lock: the agent's view is the check.
- Misses count across prompts (`misses_in_a_row`, in memory): after ten with no approval between,
  no request asks an offer until an approval (a match or a password) resets the count.
  pam_fprintd's own limit is per conversation, and its misses never reach pam_faillock.
- The guard line makes a closed conversation free: it fails at the guard, before pam_unix and
  faillock. Only a wrong password counts; an empty one would too, so it is refused here.
