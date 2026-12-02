# mars-fetch

Web fetching through curl, shared by the core daemon and the Store.

## Secret headers

- A secret header (a bearer token) goes to curl on stdin (`-H @-`), never in its arguments,
  so it doesn't show in a process list. Such a request is https-only, redirects included.
- `Http::get_with_secret_header` is a required method, with no default and no fall back to a
  plain `get`: a fake that ignored the header would hide whether one was sent, and a client
  that couldn't sign in would show as "Offline". A fake records the call or refuses it with
  `Broken`. `Replay` answers `Offline` ("not recorded signed in"): its recordings
  are keyed by URL alone, so it has no signed-in answer to give.

## Configured clients

- `Curl::new(agent)` asks like `Request::new`: http and https (redirects too), 30 s, 8 MB, no
  stall limit. That is what `from_env` hands the daemon, unchanged. A caller with its own needs
  configures a `Curl` with the same steps a `Request` has (`within`, `up_to`, `https_only`,
  `given_up_when_stalled_for`) rather than writing a second `Http` over `Request`: the thumbnail
  job (`../wallthumbs`) is https-only, 40 MB, two minutes.

## GitHub (`github.rs`)

- Unauthenticated, GitHub's API allows 60 requests an hour per address, then answers 403 or
  429. `github::get` asks plainly first and only after such a refusal looks for a token
  (`GH_TOKEN`, `GITHUB_TOKEN`, then `gh auth token`); asking signed in from the start would
  run `gh` on every request. A token goes only to `https://api.github.com/`.
- The looked-up token is kept for the process (`TokenMemo`); a 401 on the signed-in retry
  forgets it, so a revoked token is looked up again. "No token" is kept for five minutes, so a
  burst doesn't run `gh` per call, and a later `gh auth login` is still found.
- No token: the refusal is returned without a second request. A 401 on the signed-in retry
  (stale or revoked token) reports the first refusal, so callers see one "busy" answer.
- `gh` may read its token from the system keyring, which can stall: it gets a few seconds,
  waited on through a pidfd, then is killed and reaped. Callers run `github::get` off the
  async runtime (`spawn_blocking`).
- `REFUSED` is the one list of refusal codes; callers that word a "busy" answer match on it.
- The daemon's integration tests start core without `GH_TOKEN`/`GITHUB_TOKEN` and with
  `GH_CONFIG_DIR` in its scratch folder (`daemon/tests/common`), so a recorded refusal finds no
  token at once and never reads the developer's gh account. The environment is where the
  person's account comes from, so that is where a test cuts it off; `Replay` stays a plain
  recording of answers.
