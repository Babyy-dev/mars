# Fingerprints are named by Mars, keyed by fprintd's slot

fprintd stores a person's prints in ten slots named after fingers (`left-thumb` …
`right-little-finger`) and has no name of its own for a print. People add a print with whatever
finger they like, so the slot says nothing true about the finger, and showing it would be wrong
half the time.

Names live in settings.toml `[fingerprint.names]`, keyed by the slot. Adding takes the first free
slot; an unnamed print is "Fingerprint N", N the slot's place (1-10), stable while it exists.
A stored name for a slot fprintd no longer lists is dropped at the next write.

Rejected: asking which finger before adding (a question people answer carelessly, and fprintd
can't check it), and keeping names beside fprintd's own files (root-owned, per user, and gone
with a reinstall of fprintd's data). Once people have named prints, moving the names elsewhere or
re-keying them means a migration, which is why this is recorded.
