# qml/settings

The Settings app (`mars-ui --app settings`, SETTINGS.plan.md). Facts the code can't show:

- A pick applies to the whole system at once through core's trial (`theme.try`,
  `wallpaper.try`, `wallpaper.strength`/`follow` with `try: true`); `theme.trying` is on while a
  tried choice is in effect, and the Save bar shows then. Save is `settings.save`; Cancel and
  Escape are `settings.revert`. Closing the window needs nothing: core reverts when the
  process exits.
- The preview stays pinned at the top (about `previewShare` of the window) while the schemes and
  wallpapers scroll under it. It is the shell's own parts on a scene the size of this window's
  output: the wallpaper file, an editor, terminal and inbox window laid out as a desk,
  `BarFace`, and `MediaCard`, `WifiCard` or a toast `NoteCard` hung where the
  live panel hangs (centred under its bar module, as `Popover.hang`; toasts at the top left).
  They read `Theme` and live topics, so they look as the shell does; the scene is disabled, so
  nothing in it reaches a module or sends a command. A card's topics are followed only while
  its panel shows in the preview.
- The compare: the first try of a trial waits until the preview's picture is settled (loaded,
  not fading), grabs the preview as an image, and only then sends the try, so the "Saved" side
  is the saved desktop and the "Now" side follows the tried one.
- The desk's windows tile as Hyprland would: gaps and border from `hyprGapsIn`, `hyprGapsOut`,
  `hyprBorder`, `hyprRounding` (looknfeel.lua's values; core publishes no Hyprland options).
- Layout: the preview sits flush with the column's left edge with the title and the View and
  Panel lists beside it; when the window is too narrow for two lists beside it, the title, the
  switches and then the preview stack, still on the column's left edge.
- Wallpaper rows live in a ListModel that each page is appended to (cleared on a tab or
  collection change); a JS array model would remake every tile per page, which stalled the
  coast and made it leap. A thumbnail lands on its own row (`setProperty`). Thumbnails are
  `wallpaper.thumb` files, asked for once a tile comes within `wallpaperSeenAhead` of view; the
  page asks for more through ScrollBox's `reach`/`endReached`. Settings is its own process and
  outlives core's restarts, which fail every call in flight: a failed thumbnail is asked for
  again when its tile is next seen, a catalog lost to `disconnected` is not shown as an error,
  and on reconnect the catalogs are fetched and the tiles in view without a thumbnail ask again.
- Favourites are kept by core per scheme as picture URLs only. A toggle shows at once and is
  undone if core refuses; core publishes the list before it replies, so the reply ends the
  override either way. A favourite from another collection is recoloured like any picture not
  made for the scheme.
- Every failed call shows its message in one line pinned under the preview, so it is in view
  wherever the pick was made; a core without a command answers `unknown`, which shows too.
- There is no current-wallpaper card: the preview shows it. Follow and strength stay as saved;
  only the Yours editor has a strength slider.
