# Pictures

- `FilePicture`: a file's thumbnail, else the image itself when core says `image`, decoded
  off-thread at the cell's pixel size; else the kind's glyph; a folder row with `special` draws `Tokens.folderGlyph(special)`.
  A `large` one (Quick Look, preview, Properties) decodes the image itself even when a
  thumbnail exists: the shared cache's sizes stop at 512 px and Quick Look is wider. Rows and
  cells keep the thumbnail: decoding full images for an 18 px lead is slow and heavy.
  Cached when row-sized (scrolling back skips the decode) or `shared` (one picture another
  asks for at its size); `?modified=` on the source makes a changed file a new key. No glyph
  while a picture is loading, only when there is none or it failed (`marksMissing` false: none
  at all). A `large` one with `animated` plays an `AnimatedImage` (made only then) while it is
  on screen and `plays`.
- Decoding ahead: every `Image` decode in the UI runs on Qt's one pixmap reader thread, one at a
  time, newest first, and the unused-pixmap cache keeps only 2 MB, so a 30 MP photo takes
  0.3-0.5 s each time it is asked for. A `large` one keeps three decode slots and, once its
  file is shown, decodes `nearby` (the one before and the one after) into the free ones at the
  same size, so stepping to a neighbour only brings that slot to the front. A slot holding a
  wanted file is never reassigned (a reassigned `Image` drops its decode at once), and one still
  loading a file nobody wants any more is cleared, so a held arrow key cancels as it goes.
- A slot keeps its picture while redecoding the same file at a new size (`retainWhileLoading`:
  zoom `depth`, the pane's size settling) and is cleared before taking another file, so the
  previous file never shows under the new one's name. Only the front slot decodes at `depth`
  (that many times the size, for zooming in).
- `ZoomablePicture` is `Zoomable` around a `large` `FilePicture`: the one picture every viewer
  draws (Inbox's photo viewer, the Store's screenshot viewer, Files' Quick Look, and the pane with zoom off). It fits again
  when the path changes. `ownsWheel` reads the wheel itself where no `Pager` is above it
  (Quick Look): Ctrl with the wheel or two fingers zooms, two fingers alone pan once zoomed and
  otherwise pass on, so a plain scroll never zooms. `zoomedByKey` is the shared + / − / 0.
