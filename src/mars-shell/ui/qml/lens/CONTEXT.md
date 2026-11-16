# qml/lens

Circle to search (SUPER+A, `mars-shell toggle lens`). `src/mars-lens` (Python) is the spec:
canvas.py for the frozen screen, panel.py for the pills and the sheet, app.py for the wiring
and the keys. Core's side: `core/daemon/src/modules/lens/CONTEXT.md`.

## Coordinates

Everything chosen is in "doc" coordinates: logical px of the frozen shot. The card's view is
`widget = doc * k + offset`, k shrinking to 0.965 as it opens and the offset carrying the pan
(LensCanvas `toDoc` / `toView`); the pills and chips are placed in widget coordinates from it.

## Timings (from a frame-by-frame recording of the phone's version)

- Opening: k and the card's corners (26 px) over `Tokens.freezeMs` 420 on OutCubic, from the
  first frame; the wash fades in with it.
- An area grows out of its middle 30% (or glides from the last one, re-circled) over
  `Tokens.revealMs` 320 on OutBack 1.4.
- The rest follow first-order lags, canvas.py's `approach()` rates as envelopes: the wash in
  at 10/s and out at 14/s (`Feels.wash`), the area's shade and the words' highlight 16/s
  (`shade`), the pan and the laid-over translation 12/s (`shift`), the stroke 18/s once let go
  (`ink`), which first drops to 0.6. The aura turns 140°/s only while something is busy.

## Behaviour kept from the Python

- Pills: the top bar only fades (it spans the screen); the search pill grows from 0.7 at the
  bottom, the sheet from 0.96, the context pill and chips from 0.92 toward their selection.
- A loop smaller than 16 px past its 8 px pad is a tap: a word, else core's section under the
  point, else it clears. With words chosen, a drag on text changes them; a press inside a
  multi-word choice drags its nearer end; Shift moves only the focus end.
- The card slides up so the sheet doesn't cover the choice, never pushing it under the top bar
  (84 + 50 px).
- Keys (LensKeys): Escape steps back one thing at a time; letters are shortcuts only while the
  sheet is up and no field has the keyboard; typing with nothing chosen goes into the search
  pill. A field forwards its keys first, as GTK's capture phase gave app.py every key.
- The sheet's text is the user's to edit: copy, translate and search use what it holds now.

## Not kept

- Inside an area the Python drew the shot again over its aura, which also hid a translation
  laid over it there; here the translation shows inside the area too.
