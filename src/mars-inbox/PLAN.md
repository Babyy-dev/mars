# mars-inbox: plan

WhatsApp, Telegram and Gmail as parts of the desktop, not as tabs in a wrapper: a message
arrives as our notification with the sender's picture and an inline reply, the bar shows
who's unread, the launcher offers "message Judy", the lock screen shows the count, calls
ring as our own pop-up, and conversations open in our own GTK window. No Electron, no
Chromium, no web app kept loaded. Background cost measured in tens of MB, not GB.

Status (2026-11-12, evening): WhatsApp is built and running on this laptop, on
whatsapp-rust: messages, notifications, the bar count, the peek panel, the Inbox window,
photos and files both ways, and voice calls both ways (README.md says exactly what it
does and doesn't). Calls were placed and answered on this laptop before anything else
was built; the call controls in the shell have only been exercised against a stand-in
daemon so far. Later the same night, against a second phone on USB (adb): texts,
replies, reactions, a call each way (answered, muted, hung up), voice notes each way,
edit, delete for everyone and forward were all seen to arrive on that phone, and its
typing shows here. Not seen: our own "typing…" on that phone (this account hides its
"last seen and online" from everyone, which may be why; untested with it shown).
Telegram works (2026-11-14, see README): signed in by QR, 623 chats, 17 MB PSS, back up
in ~3 s on restart. Gmail is not started. Ferdium is still installed and still
bound to SUPER+C: it goes when the user says the replacement holds.

Measured here: the WhatsApp daemon rests at about 25 MB (PSS; 17 MB before calls were
linked in), against 1.63 GB for Ferdium with three services.

## Why Ferdium can't be made to do this

Measured on this laptop, Ferdium 7.1.2 (system Electron 37), Telegram + Gmail + WhatsApp:

- 1.1 GB PSS right after start, 1.63 GB after 30 minutes, then flat. WhatsApp and Gmail
  renderers ~520 MB each, Telegram ~240 MB, Ferdium's own UI ~100 MB, main + GPU process
  ~360 MB. The shell is a quarter; the three sites are the rest.
- Hibernation is off for every service (the global switch is on, but it only applies to
  services that opt in; none do). The 5-minute wake would lose chat notifications anyway.
- Every notification is "Ferdium"; we recover the service with the U+2063 hack in
  ferdium-user.js. No inline reply, no badges outside its window, no theming beyond an
  accent colour, three keyboard shortcuts total. Nothing of it can live in mars-shell.
- SUPER+C runs it bare (hl.dsp.exec_cmd), so it sits in Hyprland's own cgroup instead of
  an app scope.

The central fact: **a chat web app must stay loaded to receive messages** (WhatsApp Web is a
live WebSocket in the page; closing it stops notifications). Any plan that keeps the web
app as the thing that listens has a ~500 MB floor per chat service, whatever the engine.
The only way to a small background is to stop listening with a browser.

## The shape: daemons, and one window

**Daemons** (always on, small, no UI): one per protocol, each speaking the service's own
protocol with its own local store. They know what arrived (sender, text, media, chat,
unread counts), and they send, mark read, react, download media and place or answer
calls. Each exposes the same D-Bus interface (`org.mars.Inbox.<Service>`: chats,
messages, send, signals for new message / unread / call), so mars-shell and anything we
write later talk to one shape and never to a protocol library.

**mars-shell** owns everything you see between conversations: notifications (our daemon,
so name, icon, grouping, actions and inline reply are ours), bar unread, peek, launcher
rows, lock screen, call pop-up.

All daemons are Rust, one cargo workspace, one binary (`mars-inbox <service>`), one
process per service: shared code for the D-Bus interface and the store, and still crash
isolation and a memory cap per service. Decided 2026-11-12 (user: always-on code should
not be Python).

**The Inbox window** (a full app window for all services, not a panel; on demand, own
process, exits when closed): chat list, conversation,
composer, in GTK4 with the shared design system. Opens at the conversation that was
clicked. Its own process because a long conversation holds a lot of textures, and none of
that should stay resident after the window closes.

Per service:

| | Daemon | ToS | RAM (est., unmeasured) | Calls |
|---|---|---|---|---|
| Gmail | Rust, IMAP IDLE + SMTP (app password); Gmail API later for labels/snippets | sanctioned | ~5–10 MB | n/a |
| Telegram | Rust; grammers (pure Rust MTProto) if it covers what we need, else tdlib through its C interface. Decided by a spike | welcomed; established accounts, own api_id | 50–150 MB | later (tgcalls), phone until then |
| WhatsApp | Rust, on whatsapp-rust, as a linked device | **forbidden; bans happen** | 15–50 MB | native audio + video, see below |

Background total: ~100–200 MB against 1.6 GB today.

## What still wants a web renderer (not a browser)

- **HTML email bodies.** A WebKitGTK view (`webkitgtk-6.0`, GTK4) created for the one
  message being read: JavaScript off, remote images blocked until asked, web process gone
  when the message closes. Plain-text mail never creates one.
- **Nothing else.** Link previews are an image and two strings. Media is GStreamer or
  GdkTexture. Calls are the daemon plus PipeWire.

What the native window won't have at first: WhatsApp status, channels, communities,
polls, payments; Telegram bots' web apps, stories. For those: the phone, or "Open in
browser", which opens the site in the normal browser (Zen). We don't manage a second one.

## Calls

Corrected: open-source WhatsApp calling exists at the protocol level since 2026.

- **whatsapp-rust** (oxidezap, MIT, active daily): v0.7.0 (2026-08-07) added the media
  path. 1:1 voice in and out "against the official WhatsApp app", 1:1 video (it carries
  H.264; we encode and decode), group calls and call links. MLow codec ported from a
  reverse-engineered reference, Opus as an option. `examples/voip-cli` is a working
  client: `loopback`, `listen [accept]`, `call <jid>`, audio through cpal (ALSA, so
  pipewire-alsa here). An October 2026 issue from a user running it in production reports
  audio working both ways with one flaw (start of each talkspurt clipped at the Android
  receiver), closed the next day.
- **meowcaller** (purpshell, MIT, pure Go, sits on stock whatsmeow): in and out, audio
  with MLow, video, upgrade and downgrade mid-call; group calls marked experimental; Opus
  fallback in progress.
- whatsmeow itself, Baileys and mautrix-whatsapp still have signalling only.
- Known failures in whatsapp-rust, all recent: outbound calls with no inbound audio,
  about 1 in 4 by one report (#1098, fix merged 2026-10-23, its author says unproven);
  group calls silent after rekey (#1710). Expect to hit bugs.
- The Linux WhatsApp wrappers with calls (ZapZap, Whatsie, Ferdium) get them from the
  embedded web page; none is protocol-level.

Verified here (2026-11-12), with the library's own `voip-cli` on the linked account: an
incoming call answered, sound both ways, media up 1.5 s after answering; an outgoing call
answered on the other phone, ended cleanly by the peer. One early incoming call, placed
right after pairing while history was still syncing, never reached the tool. That picked
the library: Rust, calls built in. Video is not attempted: a video call is answered with
sound only, and group calls are left to the phone (#1710).

Not solved: echo. Nothing cancels the speakers out of the microphone, so on the laptop's
own speakers the other side may hear themselves; headphones avoid it. PipeWire's
echo-cancel module in front of the daemon's microphone is the likely fix.

Call UI, as built: the daemon rings (its own two-note ring; not under Do Not Disturb or
for a muted chat) and sends a notification with Answer and Decline; the shell shows a
card under the bar's inbox icon for as long as the call lasts (Answer / Decline, then
the time, Mute, Hang Up). Still to do: microphone and output chosen in the Sound panel
(it uses the session's defaults), other audio lowered as mars-dictate does it, video.

## WhatsApp: the risk that doesn't go away

Every unofficial client breaks WhatsApp's terms, whatever the library. In 2025 Meta's
"unauthorized tools" warning hit whatsmeow-linked accounts that only read messages, and
some were banned (whatsmeow #810). Calling from an unofficial client is newer and has
less history. Low probability; the cost is the personal number's WhatsApp.

- Pairing is the consent: the service is off until someone scans the QR in the panel, and
  the panel says the risk in one plain sentence first. Nothing is decided for Judy.
- The daemon handles `TemporaryBan` and `LoggedOut`: stop, say so, don't retry in a loop.
- Behave like a person's device: no bulk reads, no presence spam, sane client identity,
  library kept current (stale protocol versions are a known ban trigger).
- First pairing for the call spike: a second number if one is around.

## Other services

Same daemon interface for each; what differs is whether the service allows it.

| Service | Route | Standing | Notes |
|---|---|---|---|
| Any IMAP mail, Outlook.com | IMAP IDLE (Outlook: OAuth2, no app passwords since 2024) | sanctioned | same daemon as Gmail |
| Matrix, IRC, XMPP | open protocols | sanctioned | |
| Mastodon, Bluesky | official notification APIs | sanctioned | |
| SMS | KDE Connect to the phone | sanctioned | RCS send falls back to SMS |
| Slack | our own Slack app, Socket Mode, user scopes (`im:history` etc.) | sanctioned | install is the gate: any member can by default, employers often require admin approval. Documented unread counts are DMs only; channels we compute from `last_read` |
| Slack, without approval | browser session token (xoxc + cookie) | grey | undocumented; no account bans found, but Enterprise admins get anomaly alerts and can kill the session. Not on an employer workspace |
| Signal | presage (Rust) as linked device | grey, tolerated | no enforcement history against clients; Flare is the GTK prior art |
| Telegram | tdlib | welcomed | above |
| WhatsApp | whatsapp-rust | forbidden, bans happen | above |
| Instagram, Messenger, LinkedIn, X, Teams, Google Chat | mautrix libraries, browser cookies | grey to forbidden | Instagram and LinkedIn actively detect; libraries carry "may get banned" warnings. Browser tab |
| Discord | user token | forbidden, suspensions documented through 2026-11 | mostly on sending. The sanctioned path: the official client's local IPC socket with our own app gives new-message notifications only, no counts, and only while that client runs. So Discord is a browser tab, or nothing |
| Google Messages | libgm | fragile | pairing broke 2026-08 |
| iMessage | needs a Mac | no | |

## What the daemons make possible (the point of all this)

- **Notification**: sender's picture, service shown as the app, inline reply field,
  actions per service (Gmail: archive, mark read; chats: mark read, mute 1 h). Our daemon
  already does actions and images; inline reply is a new hint we define, since we own
  both ends.
- **Bar**: unread per service; click opens a peek popover: conversations with unread,
  last line, picture; click one opens the Inbox window at that chat.
- **Launcher**: state-aware rows, "message <name>" with the text typed inline, "reply to
  <last sender>".
- **Lock screen**: counts, and the last message's sender if the user wants it.
- **Focus**: our DND, per service, with schedules, instead of Ferdium's.
- **Calls**: incoming-call pop-up with Answer and Decline, and a small call window.
- **Later**: a compose popover for short replies without opening the window; search across
  services in the launcher; the whole thing is also what a future phone-like UI would read.

## Background RAM, the full list of levers

1. Daemons instead of pages (the big one: 1.6 GB → ~0.1–0.2 GB).
2. No UI toolkit in the daemons. GTK, textures and fonts live in mars-shell (already
   resident) and in the Inbox window (gone when closed).
3. Stores on disk (SQLite), not in memory: the daemon keeps the connection and a small
   recent window; the Inbox window pages history from the store.
4. Media downloaded on view, cached on disk with a size cap, thumbnails only in lists.
5. Each daemon its own systemd user service with `MemoryHigh`, so a leak is squeezed
   into zswap and visible, not silently eaten. Never inside the mars-shell host: a
   protocol stall must not restart the bar.
6. Idle network: one long-lived connection per service, protocol keepalives only (IMAP
   re-IDLE every 10 min, WhatsApp and Telegram their own pings). No polling timers.
7. Measure with PSS from `/proc/<pid>/smaps_rollup`, never RSS; `memory.current` of the
   service cgroup for the kernel's view.

## Judy's laptop

- `packages.txt`: `rust` (or `go`) for the WhatsApp daemon, `tdlib`, `webkitgtk-6.0`,
  Python IMAP library; decided as each step is built. Daemons build from setup.sh
  through `build`, outputs gitignored, services enabled there.
- Accounts are per machine: sessions and app passwords under `~/.local/state/mars/inbox/`
  and `~/.config/mars/inbox/`, never tracked. A service with no account is not started.
- Her Gmail is a disabled Ferdium service here; each laptop lists its own accounts.

## Order

Done: the call spike (1), the daemon core and WhatsApp messages (2), the Inbox window
(3), WhatsApp calls in the shell (4, sound only), Telegram messages (5).

Next:

- **Living with it**: a few days of WhatsApp through this instead of Ferdium, fixing
  what that turns up. Then SUPER+C opens the Inbox, and Ferdium's WhatsApp service goes.
- **Telegram**: done (5), and level with Telegram's web app in Ferdium (2026-11-14):
  styles, bots' buttons, channels (views, Mute where you can't post), forum topics,
  folders, polls, pins, search, a chat's details and members' admin, voice messages,
  albums, "@name" lookup, mentions. Left: calls, stories, sticker and GIF pickers,
  scheduled sends. What the 2026-11-12 check found: `grammers` 0.12.0 (2026-11-08,
  on crates.io, pure Rust on tokio) has what the daemon needs: sign-in by code and 2FA
  password, a session file, an updates stream with gap filling, send, media up and down,
  dialogs, mark as read, edit and delete events. Unread counts and mute state come from
  the raw dialog; read receipts and typing only as raw updates. Known trouble: its
  `catch_up` after listing dialogs can stall updates for minutes (#32, leave it off and
  resync dialogs on reconnect) and a rare panic after weeks (#29; the unit restarts it).
  tdlib is the fallback and worse to ship (`tdlib-rs` pins a libtdjson the AUR package
  doesn't match). Needs from you: an api_id and api_hash from my.telegram.org, then the
  login code. Telegram's terms for unofficial clients: don't hide read receipts or typing,
  and don't call it "Telegram".
- **Gmail**: `async-imap` 0.12 over `tokio-rustls`, signed in with an app password (still
  offered for personal accounts with 2-Step Verification, no end date announced; OAuth
  would need a Google Cloud project and re-signs in hourly). One connection idling on
  INBOX; it wakes for every tab, so each wake asks `X-GM-RAW "category:primary"` to tell
  what's worth a notification. The password is read from a file or the keyring, never
  pasted anywhere. HTML bodies in a WebKitGTK view that is thrown away when closed;
  `mail-parser` to read, `lettre` to send.
- **Widgets**: launcher rows ("message Judy"), the lock screen's count, focus modes,
  search across services.
- WhatsApp's gaps: sending reactions, stickers, voice notes recorded here, video calls,
  echo cancelling on calls, choosing the call's microphone and output.
- Ferdium hygiene (launch through uwsm-app, Sentry off, resume reload off) was never
  done and isn't worth doing now: it is on its way out.

## Open risks

- The WhatsApp ban risk above. Also: whatsapp-rust is pre-1.0 with breaking releases and
  pins a nightly toolchain; pin a commit, update deliberately.
- Call quality is someone else's reverse-engineered codec. The spike decides whether it
  is good enough to be the only way to take a call on the desktop.
- Building a conversation UI is the big cost of this revision: weeks, not days, and it is
  ours to maintain. The interface between daemon and UI keeps that from being rewritten
  per service.
- Telegram "observes" accounts on third-party clients; long-established accounts and our
  own api_id only.
- Gmail IMAP IDLE drops at ~29 minutes and on NAT timeouts: re-IDLE every 10 minutes,
  TCP keepalive on.

## Research notes (2026-11-12)

- WebKitGTK: Arch PKGBUILDs pass no WebRTC flags; upstream `ENABLE_WEB_RTC` is OFF for
  GTK at 2.54.2; 2.54 release notes say WebRTC is disabled; Igalia plans LibWebRTC on by
  default in 2.56. `enable-site-specific-quirks` forces a Macintosh UA on whatsapp.com and
  overrides `set_user_agent`. Default notification path is a D-Bus client to
  org.freedesktop.Notifications with `g_get_application_name()`; `show-notification`
  lets the app take over. No badge API in the GLib bindings. `MemoryPressureSettings`
  (limit/strict/kill thresholds), `terminate_web_process()` as discard,
  `DOCUMENT_VIEWER` cache model to drop prewarmed processes.
- Chromium: `DiscardEligibilityPolicy` protects `kWebApp` and the active tab, so Memory
  Saver never discards app windows. Linux notification bridge hard-codes app_name
  "Chromium" + `desktop-entry chromium`, origin in the body. `--load-extension` still
  works in Chromium (not branded Chrome). No Linux memory-pressure monitor. Freezing
  (`Page.setWebLifecycleState`) stops WebSocket delivery; not useful for chat.
- Qt WebEngine 6.12 (Arch): `--in-process-gpu`, network in-process; `QWebEnginePage::
  LifecycleState::Discarded`; `setNotificationPresenter`; WebRTC with PipeWire capture
  (`--enable-features=WebRTCPipeWireCapturer`).
- whatsmeow: active (Nov 2026); send/receive text, media, reactions, receipts, presence,
  history sync; calls: events + `RejectCall` only. ~10–50 MB. Ban thread: tulir/whatsmeow
  #810. whatsapp-rust claims calls incl. audio codec, unverified, no Python bindings.
- Telegram: Telethon 1.45 (maintenance, Codeberg), aiotdlib / `tdjson` wheel for tdlib;
  tdlib needs `use_message_database` or RAM grows; TDLight adds memory knobs.
- Gmail: Atom feed is Workspace-only now; IMAP IDLE sanctioned; Gmail API `users.watch`
  works with a Pub/Sub *pull* subscription (no public endpoint), renew daily; deep link
  `#all/<hexThreadId>`.
- Prior art: Beeper Desktop runs bridges on-device and exposes a local REST/WebSocket API
  (Electron, though); Tangram (GJS, WebKit 6) for the view-side plumbing; Chatty (Phosh)
  for small native clients with dock badges; Flare (Signal linked device, GTK4).
- Matrix route (Tuwunel + mautrix bridges + own client): ~400 MB, same libraries, same
  ban risk; one uniform API but nothing we need that the direct listeners don't give.
- Calls (second pass): whatsapp-rust releases page (v0.6.0 signalling only, v0.7.0 media
  path, PRs #918 voice, #1024 video, #1130 group); issue #1615 (talkspurt clipping);
  purpshell/meowcaller README; fenleon/whatsmeow-voip (spec from whatsapp-rust, Go crypto
  only so far). Cloned whatsapp-rust at baa3cfa (2026-11-11) into
  `~/.cache/mars-inbox-spike/`; toolchain pin nightly-2026-06-16; not built yet.
- The first revision's view-engine comparison (Chromium app mode, Qt WebEngine,
  WebKitGTK WebRTC status) is in git history (952bfde) if a web view is ever wanted.
