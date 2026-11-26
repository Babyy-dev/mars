# mars-core-proto

The wire protocol (INTERFACE.md section 2), shared by the daemon, mars-core-ctl, the tests and
the benchmarks so all of them agree at compile time. Only std and serde: mars-core-ctl links
it and has to start fast.

## Rules of the wire

- One compact JSON object per line. Compact JSON never holds a raw newline, so `\n` is a safe
  end, and `nc -U` plus typing is a working client. A line over 16 MiB closes the connection.
- `read_line` appends: a read that times out mid-line keeps what it had and the next call goes
  on from there. The caller clears the buffer once it has used a line.
- Every message has a `"t"`. Unknown fields are ignored in both directions, so additions never
  break an older peer. `PROTO` is bumped only for breaking changes.
- `hello`'s `role` stays a string so core can answer an unknown one with `bye why=role` rather
  than a parse error.
- A `cmd` without an `id` is fire-and-forget: no reply, the latest one wins.
- Core-to-client messages borrow their payloads (`Cow`) so the daemon serializes a large
  snapshot without copying it; a client always holds them owned (`Msg`).
- `snap` can come at any time and replaces what the client had. It has no `seq` for streams.
  `ready: false` means the topic's module hasn't published yet (or is restarting): the value is
  a placeholder and the ui shows its loading look. Absent means ready.
- A big list's `snap` has `more: true` and is followed by `rows` lines (same `seq`, appended,
  the last without `more`; INTERFACE 2.3). The `Mirror` appends them (`parts_due`, not
  `ready` until the last) and reports a topic from `apply` only once it is whole; `rows` for
  another `seq`, or a change while parts are due, is a `Gap`. `mars-core-ctl snap` and the
  tests' `common::snap` print or return only the whole list.
- Topic arguments: `module.name/arg/arg`, each argument percent-encoded except RFC 3986's
  unreserved characters (`inbox.thread/whatsapp/12036302%40g.us`).
- The socket's directory: `MARS_CORE_DIR`, else `$XDG_RUNTIME_DIR/mars` (the dev core:
  `mars-dev`). With no `XDG_RUNTIME_DIR`, `/run/user/UID`; the uid is
  read from the owner of `/proc/self` to avoid libc.

## State topics: merge patches

RFC 7396: objects merge, `null` deletes a key, everything else (arrays included) is replaced
whole. Because `null` means delete, a key holding null and a missing key are the same state;
`normalize` drops null-valued keys (not inside arrays) so core's copy and a client's copy built
from patches are equal byte for byte. `diff` expects both sides normalized.

## List topics: index ops

Rows carry string ids. A row's list identity is its `list_id` when it has one, else its `id`: a
row whose `id` changes (a sent message's stand-in getting the service's id) keeps a `list_id`, so it
is updated in place instead of removed and inserted again. Modules publish whole lists; `list::diff` turns a change into
insert/remove/update/move ops that map one to one onto a toolkit's list model, so a row that
only changed is updated in place and a row that moved keeps its widget and animation.

- Each op's index means the list as the ops before it left it. `move`: the row is taken out at
  `from` and ends up at index `to` of the result.
- Order: removals from the back (runs merged, indices stay put); then moves and inserts placed
  from the end of the new list toward the start, each right before its successor; last the
  updates, at final indices.
- Rows on one longest increasing run of their new positions never move, so one row going from
  the top to the bottom is one move, not one per row it passed.
- Placing is O(n log n): every row gets a slot in one sorted order up front (a kept row by its
  old place; a placed row just before the next row that stays, by new index), and a Fenwick
  tree of filled slots (`places.rs`) turns a slot into an index. 40k reversed rows were 4.8 s
  with linear searches.
- One `reset` instead when: a row has no string id or ids repeat; nothing was kept and both
  lists are non-empty; or there are more ops than rows. Never when the list empties: `remove`
  keeps the rows' identity so the ui can animate them out.
- An op that doesn't fit the client's copy means the copies disagree: the client sends
  `resync`. The `Mirror` reports that as a `Gap` (also for a `seq` that isn't the next one).
