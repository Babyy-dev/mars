# job

`store.run`, `store.cancel`, `store.dismiss` and the `store.job` state (STORE-BUILD.plan.md
contract §4, §5). The root half is `/etc/mars/store-helper` (`root/etc/mars/store-helper` in the
dotfiles); its line protocol is the contract this folder follows.

- A job runs a kept plan (`KeptPlans`, by id), never a plan the UI sends back, so the packages
  shown in the sheet are exactly the ones handed to the helper.
- Plan → helper verb: repo install `install TARGET`; any plan with `system_first` (behind the
  mirrors) `update NAMES [--built ...]`; AUR install `install-built BASE@COMMIT/PKG[,PKG]...
  [--repo DEPS...]`, consecutive builds of one base joined; remove `remove TARGET`; Update all
  `update`; repair `repair`. The AUR verbs belong to the helper's R2 slice: until it lands the
  helper exits 2 and the job fails as `pacman_failed`.
- One job at a time per mars-store; across processes the Mars lock decides: a `flock` on
  `/run/mars-store/lock` (opened read-only, made by tmpfiles) held from before the password to
  the outcome. Any account can open it, so it only puts Store jobs in turn. pacman's
  PreTransaction hook refuses other pacmans only while the helper holds its own flock on
  `/run/mars-store/job.lock` (root's alone), so no account can hold pacman off. The lock
  and pacman's `db.lck` are checked every 500 ms while waiting (stages `waiting_lock`,
  `waiting_other`) so a cancel there is answered at once. A repair doesn't wait on `db.lck`:
  removing a stale one is its job.
- pkexec exits 126/127 when the password is refused or dismissed; only before the helper's
  `{"started":true}` line is that `auth_refused`, and the job ends `canceled`, not `failed`:
  a dismissed password prompt is the person saying no, so the Store shows nothing for it. A helper that ends without `done` or `failed`
  is `pacman_failed`, unchanged unless `changing` was seen.
- Cancel writes `cancel\n` to the helper's stdin (the user can't signal a root process); the
  helper ignores it once pacman has begun changing files, which is when `cancellable` turns
  false.
- The live pacman data is read again on the job's thread before `done` is published, so a row
  never shows the finished job beside the old Install button.
- Window gone (serve's stdin closed): the job runs to its end and nothing more is written to
  stdout (core no longer reads it), then mars-store exits. The helper's stdin is a separate pipe,
  so its closing never cancels anything.
- `outcome.hook_errors` names the hook whose description pacman printed last before "error:
  command failed to execute correctly"; `pacnew` counts pacman's "installed as ….pacnew"
  warnings; `lines` keeps the first 20 warnings.
