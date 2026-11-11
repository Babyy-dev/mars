# mars-inbox: plan

WhatsApp, Telegram and Gmail as parts of the desktop, not as tabs in a wrapper: a message
arrives as our notification with the sender's picture and an inline reply, the bar shows
who's unread, the launcher offers "message Judy", the lock screen shows the count, and the
full web app opens only when you want it. Background cost measured in tens of MB, not GB.

Status (2026-11-12): ideation + research done (below), nothing built. Ferdium stays until
step 4.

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

## The shape: listeners and views

Two tiers, so each service's background cost is a listener, not a web page.

**Listeners** (always on, one small daemon, `mars-inbox --daemon`): speak each service's
protocol just enough to know what arrived: sender, text, picture, chat id, unread counts,
and to send a short reply and mark read. They feed mars-shell: notifications (through our
own daemon, so app name, icon, grouping and actions are ours), unread state for the bar,
lock screen and launcher, and a "peek" list of conversations.

**Views** (on demand): the real web app, in a Chromium app-mode window with a persistent
profile, opened from a notification, the bar or SUPER+C, at the conversation that was
clicked. Closed again after N minutes unfocused, because the listener covers notifications.
When no view is open the sites cost nothing.

Per service:

| | Listener | ToS | Listener RAM (est.) | Calls |
|---|---|---|---|---|
| Gmail | IMAP IDLE (app password), later Gmail API + Pub/Sub pull for snippets/labels | sanctioned | ~25 MB | n/a |
| Telegram | Telethon in Python (own api_id), or tdlib via tdjson if we want its chat cache | welcomed; established accounts only | 50–150 MB | web app or phone |
| WhatsApp | whatsmeow (Go) as a linked device, over a Unix socket | **forbidden; bans happen** | 20–50 MB | receive + decline only |

WhatsApp is the hard case and gets its own section. Google Messages: the only library
(libgm) has been broken for new pairings since 2026-08; skip. Discord: user-account
automation is forbidden in writing; a view only, if at all.

Background total with all three listeners: ~100–200 MB, against 1.6 GB today. With
WhatsApp kept as a live web page instead (the no-risk option): ~700 MB.

## The view engine

Calls decide it. WhatsApp Web calls work in Chrome, Edge, Safari and Firefox; WhatsApp
also gates calling on Chrome detection, so an unknown engine with WebRTC isn't enough.

- **System Chromium, `--app=URL`, one shared profile for all three sites** (chosen).
  Pays browser + GPU process (~360 MB) once, and only while a view is open. Current
  engine, calls work, nothing to build. Per-site `app_id` for Hyprland rules comes from
  installed-PWA ids or one profile per site (then ~360 MB each; not worth it).
  Limits, and what covers them: notifications arrive as "Chromium" with the origin in the
  body (hard-coded in Chromium's Linux bridge), so our daemon re-attributes by origin and
  drops them while the listener for that service is up. Memory Saver never discards
  app-mode windows (they're the active tab of their window), so "discard" is "close the
  window", which is fine once the listener holds notifications. Unread counts, if ever
  needed from the page, come from the window title ("(3) WhatsApp", "Inbox (5)") via
  Hyprland events, or over `--remote-debugging-pipe`.
- **Qt WebEngine (PySide6)**: the leanest Chromium: GPU and network run in-process,
  `setNotificationPresenter` hands us title/body/icon/origin, `setLifecycleState(Discarded)`
  is a real discard that keeps the view. Chromium ~140 vs 156. The fallback if app-mode
  Chromium's limits bite; not first, because with listeners we don't need its two extras.
- **WebKitGTK 6.0**: GTK-native, could sit inside mars-shell panels, notifications and
  user scripts first-class. But Arch's 2.54 build has WebRTC compiled out (upstream
  default); the new LibWebRTC backend is planned for 2.56 (~March 2027). WhatsApp also
  ignores a custom UA on whatsapp.com unless site-specific quirks are off, and nags for the
  Mac app. Re-evaluate at 2.56. Not for WhatsApp before then.
- **Electron**: Chromium plus the two extra processes we're removing. No.
- **Native Telegram Desktop**: ~340 MB idle, heavier than Telegram Web K in a shared
  Chromium. Not needed once the listener exists.

What we don't gain: the web app itself is no faster, and while it's open it costs what the
site costs. The gains are the background floor and that everything around the page is ours.

## WhatsApp

whatsmeow is what mautrix-whatsapp and Beeper use; a quiet personal linked device is the
best case. But in 2025 Meta's "unauthorized tools" warning hit whatsmeow-linked accounts
that only read messages, and some were banned (whatsmeow #810, closed "not planned").
Low probability, and the cost is the personal number's WhatsApp. It can't be the default,
and it can't be decided for Judy.

So: WhatsApp has two listener modes, chosen per machine (gitignored config, setup.sh
writes the safe default):

- `web`: WhatsApp Web stays loaded in its own Chromium window as the listener, in a
  systemd scope with `MemoryHigh` so cold pages go to zswap instead of RAM. A small
  extension (`--load-extension`, content script + native messaging to the daemon) reads
  new messages and unread counts from the page, so notifications, badges and peek work the
  same as the other services. Inline reply through the page's composer is possible but
  fragile; start without it. Floor ~400–500 MB, zero ban risk, no code in the protocol.
- `linked`: whatsmeow sidecar. Everything the other services have, plus "incoming call
  from X" with Decline (whatsmeow can reject, not answer). Handle `TemporaryBan` and
  `LoggedOut` events by falling back to `web` and saying so. Opt in, with the risk
  spelled out in the panel, not buried.

Calls in either mode: the phone, or the WhatsApp Web view (Chromium, mic/camera
permission granted once). An incoming call in `linked` mode shows a pop-up with
"Open WhatsApp" and "Decline".

## What the listeners make possible (the point of all this)

- **Notification**: sender's picture, service shown as the app, inline reply field,
  actions per service (Gmail: archive, mark read; chats: mark read, mute 1 h). Our daemon
  already does actions and images; inline reply is a new hint we define, since we own
  both ends.
- **Bar**: unread per service; click opens a peek popover: conversations with unread,
  last line, picture; click one opens the view at that chat
  (`web.whatsapp.com/send?phone=`, `web.telegram.org/k/#<peer>`, `mail.google.com/mail/u/0/#all/<hex>`).
- **Launcher**: state-aware rows, "message <name>" with the text typed inline, "reply to
  <last sender>".
- **Lock screen**: counts, and the last message's sender if the user wants it.
- **Focus**: our DND, per service, with schedules, instead of Ferdium's.
- **Calls**: incoming-call pop-up (WhatsApp `linked` mode; Telegram via tdlib events).
- **Later**: a compose popover for short replies without opening the view; search across
  services in the launcher; the whole thing is also what a future phone-like UI would read.

## Background RAM, the full list of levers

1. Listeners instead of pages (the big one: 1.6 GB → ~0.1–0.2 GB).
2. Views close after N minutes unfocused; reopen is a Chromium cold start (3–5 s for
   WhatsApp Web with the session kept). If that grates, keep the browser process warm
   with an `about:blank` window (~360 MB) for a while after the last close.
3. Every view in its own systemd scope (`systemd-run --user --scope`), with `MemoryHigh`
   on the WhatsApp `web`-mode window so reclaim compresses cold pages into zswap. Chromium
   has no Linux memory-pressure monitor, so this is the kernel squeezing it; set the
   budget from measurement (`memory.current` minus `file` in `memory.stat`), too tight
   thrashes code pages.
4. The daemon in its own process, not the mars-shell host: a protocol library stall must
   not restart the bar. Python + Telethon + aioimaplib ~60–80 MB; whatsmeow sidecar
   ~30 MB.
5. Measure with PSS from `/proc/<pid>/smaps_rollup` summed over the tree, never RSS
   (shared libraries count once). The scope's `memory.current` for the cgroup view.

## Judy's laptop

- `packages.txt`: `chromium` (already here), `go` if `linked` mode is built, Python libs
  through the same venv pattern as mars-dictate or AUR packages (`python-telethon`,
  `python-aioimaplib`), decided when building step 1.
- whatsmeow builds from setup.sh (Go, gitignored binary); `linked` mode is per-machine
  config, default `web`.
- Accounts: app passwords and api_id/api_hash live in a gitignored file under
  `~/.config/mars/inbox/`; setup.sh creates the file with comments, the panel fills it.
- Her Gmail is already a (disabled) Ferdium service here; the config is per machine so
  each laptop lists its own accounts.

## Order

0. **Stop the bleeding in Ferdium** (ten minutes, reversible): launch through uwsm-app
   (own scope), Sentry off, resume reload off, delete the three dead services,
   hibernation on for Gmail only.
1. **Gmail listener** (IMAP IDLE): no risk, smallest, proves the whole pipeline:
   daemon, notification with actions, bar count, peek, deep link into a Chromium app
   window. Gmail leaves Ferdium.
2. **Telegram listener** (Telethon first; tdlib if the chat cache earns it). Telegram
   leaves Ferdium.
3. **Views**: the Chromium app-window launcher in mars-shell (shared profile, scope per
   window, auto-close, origin-based notification dedupe), SUPER+C becomes "open the peek
   / last service".
4. **WhatsApp**: `web` mode first (extension bridge). Ferdium goes. Then `linked` mode as
   an opt-in, if wanted here.
5. **Widgets**: inline reply, launcher rows, lock screen, focus modes, compose popover.
6. **Revisit the engine**: WebKitGTK 2.56 (GTK-native views inside the shell) or Qt
   WebEngine (discard API) if app-mode Chromium's limits bite.

## Open risks

- WhatsApp changes its web UA allowlist or DOM without notice; `web` mode's extension
  needs a maintenance habit. `linked` mode carries the ban risk above.
- Telegram "observes" accounts on third-party clients; use only long-established accounts
  and our own api_id, never a copied one.
- Gmail IMAP IDLE drops at ~29 minutes and on NAT timeouts: re-IDLE every 10 minutes,
  TCP keepalive on. Passkey-only Google logins work in Chromium (not in WebKitGTK).
- Duplicate notifications while a view is open: drop Chromium's by origin when the
  service's listener is up; when the view is focused, show neither.
- Chromium's app-mode `app_id` on Wayland: verify what Hyprland sees before writing rules.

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
