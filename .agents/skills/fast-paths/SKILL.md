---
name: fast-paths
description: Patterns for making anything that reads many items (folders, lists, messages, search results, thumbnails, previews) feel instant at no idle cost. Use when building or reviewing code that lists, loads, scans, decodes, caches or previews things, when a view waits before showing anything, or when someone says a screen is slow to open or scroll.
---

# Fast paths

The rules below are the defaults for any code that reads a lot of items or does work per item.
Apply them while writing the first version. They are obvious once listed, and leaving them out is
what makes a view feel slow.

## Show something at once

- **Stream, never all-or-nothing.** Publish results in parts (every N items or every ~100-200 ms,
  whichever comes first) so the first screen appears before the last item is read. Keep a
  `loading` / `complete` flag so the view can tell "more is coming" from "this is everything".
- **Order the work by what is on screen.** Do the visible rows first, then one screen either side,
  then nothing. Work for rows that are not near the screen waits until they are.
- **Cheap facts first, expensive facts later.** Names and kinds come from the directory read;
  sizes, dates, MIME sniffing, thumbnails and counts arrive afterwards as edits to rows that are
  already shown. Sorting by a fact that isn't known yet is the one reason to wait for it.
- **Keep the old picture until the new one is ready.** Replacing content with a blank or a
  spinner while the next version loads reads as a blink.

## Stop work nobody wants

- **Every long job is cancellable, and checks often.** A flag checked between items, not only a
  task handle: aborting a join handle does not stop a running blocking closure.
- **Cancel when the last watcher leaves.** A read for a folder, chat or preview the user has
  already moved past is wasted work competing with the one they're looking at.
- **Debounce what the user passes through.** Holding an arrow key through 30 items shouldn't start
  30 reads. Start the read after the cursor settles (~60-80 ms), or start it and cancel it on
  leave. The first item a view opens on starts at once.
- **A newer request supersedes the older one for the same target.** Keep one job per key; a
  second request either joins it or replaces it.

## Do less per item

- **Batch system calls.** Read a cache directory once into a set instead of probing it with one
  `stat` per item. Prefer one `readdir` over N `open` attempts.
- **Parallelise independent per-item I/O** across a few threads (2-4, scoped), not one thread
  per item and not the whole machine. Cold disks and slow mounts are where this pays.
- **Edit, don't rebuild.** When one item changes, send a row edit at its sorted position
  (binary search), never a full re-sort and re-send of the list.
- **Coalesce bursts.** Many change events in a short window become one refresh; a change that
  lands while a refresh is running marks it dirty and runs once more after.
- **Decode at the size shown.** Ask the decoder for the displayed pixel size (times the scale
  factor), never the full image for a thumbnail.

## Caches

- **Prefer the shared cache other apps already fill** (the freedesktop thumbnail cache, the icon
  theme cache) over a private one.
- **Every cache has a bound and an exit.** A cap in bytes or rows, least-recently-used eviction,
  and an idle expiry. A cache with no bound is a leak with a delay.
- **Revalidate cheaply.** Keep a stamp (mtime, size, inode, revision) with the cached entry and
  compare it on reuse instead of re-reading the content.
- **Memory for "go back", disk for "next week".** A few recently left views fit in RAM with a row
  cap and expire on idle; anything meant to survive a restart goes to disk with a byte budget and
  oldest-first pruning.

## Isolate what can hang or blow up

- **Anything that can stall (network mounts, FUSE, removable media) runs behind a deadline**, in a
  helper process if a stuck syscall can't be interrupted.
- **Decoders of untrusted files run with limits** (time, memory, pixels). Cap memory with
  `RLIMIT_DATA`, not `RLIMIT_AS`: decoders reserve far more address space than they touch.
- **Skip expensive extras on slow filesystems**: no thumbnail generation, no recursive sizes, no
  content sniffing on network mounts unless asked.

## Zero idle cost

None of the above may cost anything while the feature is unused: no watcher, thread, timer or
cache exists until something on screen needs it, and all of it is released when that thing
closes (or after a short idle expiry for "go back" caches). Measure RAM and CPU at rest before
and after adding a cache or a pool.

## Checking

- Time to first row, not only time to last row, on a large folder or list (10k-100k items) and on
  a cold cache (`echo 3 > /proc/sys/vm/drop_caches` needs root; a freshly mounted drive works too).
- Hold an arrow key through a long list and watch CPU: it should stay near idle.
- Leave a view mid-load and confirm the work stops (CPU drops, no more results published).
