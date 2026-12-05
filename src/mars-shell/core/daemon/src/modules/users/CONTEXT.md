# users

Settings > Users (INTERFACE 3.25c). Facts the code can't show:

- Accounts are accounts-daemon's (`org.freedesktop.Accounts`, package `accountsservice`). It is
  D-Bus activated, so calls go without `NoAutoStart` and nothing needs enabling. Every call
  goes through `util::bus_call::answered` with `Call::may_ask_password`
  (`AllowInteractiveAuth`): polkit decides, and an ask is drawn by core's own agent
  (polkit/). Your own name and picture are `change-own-user-data` (no ask for the active
  session); adding, removing, the Administrator switch and a new account's password are
  `user-administration` (an admin password ask). A refused or cancelled ask comes back as
  `PermissionDenied`, answered as `denied` (`CmdError::from(&CallError)`). Reads have 10 s; calls
  that may draw an ask have 5 minutes.
- Settings shows adding, removing and the Administrator switch disabled for a non-admin, with a
  line saying an administrator can; polkit still decides if a command arrives anyway.
- Administrator is accountsservice's account type 1, which on Arch means membership of `wheel`.
- "me" is `FindUserById(getuid())`; `others` is `ListCachedUsers` without me and without
  system accounts. The whole listing is read again on any signal of the service (`Changed`,
  `UserAdded`, `UserDeleted`), after a 50 ms quiet gap, and only while a `users/*` topic is
  followed: no connection, match rule or read before the first open, and all of it is dropped
  with the last close. Acting commands run as tasks beside the loop, since a polkit ask can
  wait minutes. `users.remove` and `users.set_admin` take one shared turn (a mutex the listing
  owns), each reading the listing and checking the last administrator inside it, so two at
  once can't both pass the check.
- `SetIconFile` copies the file into `/var/lib/AccountsService/icons/NAME` (world-readable;
  the topic's `picture` is that copy, so the path never changes when the picture does).
  accountsservice refuses a file over 1 MB, so a larger one is decoded with `mars-picture`,
  shrunk to 480 px on its longest side and saved in the runtime dir under a name of its own per
  call (PNG if it has alpha, else JPEG), then deleted. After it took the file, the file given
  to it is also copied to `~/.face`, which login screens and some apps read. The lock screen
  shows no picture or name.
- Your own password is changed by running `passwd` (no arguments: the caller's account) with
  its stdin piped and stdout and stderr on one pipe, in the C locale, so PAM checks the current
  password and the system's password rules apply. Each answer is written only after its
  prompt shows (`Current`, `New`, `Retype`): PAM's text conversation reads one `read()` per
  answer, so lines sent ahead are lost. A prompt asked a second time means the last answer was
  refused (`BAD PASSWORD: …`, a mismatch): core stops `passwd` and answers with its last line,
  instead of retrying. A non-zero exit right after the current password whose last line is
  PAM's `Authentication failure` or `Authentication token manipulation error` is
  `wrong_password`; any other is `refused` with that line (`password unchanged` skipped).
  The PAM stack is root/etc/pam.d/passwd: system-auth plus `pam_gnome_keyring.so
  use_authtok`, so the login keyring's password follows only if it was the old login password.
- Passwords are taken out of the command's args (`Value::take`) into `Secret`, which zeroes its
  bytes when dropped; the line written to `passwd` and libcrypt's work area are `Secret`s too.
  The socket's read buffer and serde's parse are outside reach. cmdlog redacts `users.password`
  (`old`, `new`) and `users.add` (`password`). No error message carries a password: they are
  `passwd`'s own lines or accounts-daemon's. cmdlog builds the logged args field by field and
  never copies a secret field.
- A new account's password goes to accounts-daemon already hashed (`SetPassword` takes a crypt
  string): yescrypt with libxcrypt's default cost, from `libcrypt.so.2` loaded at the call
  (`crypt_gensalt_rn` draws its own random bytes; `crypt_rn` gets a 16-byte aligned work area,
  and a hash not starting `$y$` is refused). It is hashed before `CreateUser`, so a hashing
  failure leaves no account behind; a `SetPassword` failure after it removes the new account
  again (`DeleteUser`, files kept) and the error says so, or says the removal failed too.
- Removing keeps the home folder (`DeleteUser` with `removeFiles` false). Core refuses removing
  yourself, changing your own Administrator switch, and removing or demoting the last
  administrator (`refused`), reading the listing fresh for each.
