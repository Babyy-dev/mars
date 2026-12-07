# lock: unlocking the shell's own lock screen

The password check behind `ui/qml/lock` (the ui holds the ext-session-lock; this module only
says yes or no). The fingerprint reader on the lock screen is the `fingerprint` module's
(`fingerprint.unlock`, `fingerprint.events`, modules/fingerprint/CONTEXT.md): one owner decides
who holds the reader. The ui half: ui/src/shell/CONTEXT.md (lock surfaces) and ui/qml/lock/CONTEXT.md.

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

## State

`lock {ready, checking}`; no events since the fingerprint moved out.
