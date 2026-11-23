# lock: unlocking the shell's own lock screen

The password check and the fingerprint reader behind `ui/qml/lock` (the ui holds the
ext-session-lock; this module only says yes or no). The ui half: ui/src/shell/CONTEXT.md (lock surfaces) and ui/qml/lock/CONTEXT.md.

## Password (`lock.check {secret}`)

- libpam loaded at run time (`pam.rs`, `pam_start_confdir`), service `mars-lock`
  (`root/etc/pam.d/mars-lock`, installed by `root/apply.sh`: `auth include login`, hyprlock's
  stack). Only `pam_authenticate`, as hyprlock: system-auth's `pam_faillock.so authsucc` clears the
  tally on success inside the auth phase, so no `pam_acct_mgmt`.
- pam_unix checks the calling user's own password through its setuid `unix_chkpwd`, so a user
  process can do this.
- Every prompt is answered with the secret (hyprlock does the same). Error and info messages
  become the refusal's `msg`, joined: pam_faillock's "The account is locked due to 3 failed
  logins." and "(N minutes left to unlock)" reach the screen that way. Without any, the refusal
  says "Authentication failed".
- Every failed conversation counts toward pam_faillock (3 lock the account for 10 minutes, this
  screen included). So: an empty secret is refused before PAM, an observing core refuses the
  command (nothing runs PAM unattended), and one check runs at a time (`busy`).
- PAM blocks (pam_unix waits ~2 s after a wrong password), so it runs on the blocking pool.
- `MARS_PAM_DIR` points PAM at another config folder: tests stand a `pam_exec` script in for the
  password and `pam_echo` in for faillock's message, so no test touches the account.

## Fingerprint (fprintd)

- Runs while the ui shows `unlock` (the prompt of our own lock), never for `lock` alone: a
  fallback hyprlock claims the reader itself.
- `GetDefaultDevice` (D-Bus activates fprintd), statuses subscribed before `Claim("")` (the
  caller) and `VerifyStart("any")`. `verify-match` -> event `lock.matched`; `verify-no-match` ->
  `lock.missed {message}` and a new scan, up to `MOST_MISSES` (10; hyprlock stopped after 4,
  which the user hit). Any other status with `done` starts the scan again without counting a miss:
  this machine's Egis driver ends a scan after ~30-40 s with `verify-unknown-error`, which made
  hyprlock give up until the next wake. A call failing or the signals ending starts over from the
  manager, waiting 1 s, doubling to 30 s.
- Hiding the prompt aborts the task. Its own system-bus connection closes with it and fprintd
  releases a claim whose owner left the bus.
- State `lock {checking, fingerprint: off|observing|waiting|rested|none|no-prints}`.
