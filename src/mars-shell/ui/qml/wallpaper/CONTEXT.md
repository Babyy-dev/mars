# qml/wallpaper

The desktop picture, drawn by the shell instead of swaybg (whose restart on every change
blinked the screen). One `Wallpaper` layer surface per output on the Background layer, ignoring
exclusive zones, keyboard none and input-transparent, so desktop clicks reach the compositor.
Hyprland must not animate it: `hl.layer_rule({ match = { namespace = "^mars-wallpaper$" }, no_anim = true })`.

- The picture is `WallpaperPicture` (qml/design), the same part the Settings preview shows, so
  both always show the same file the same way: `wallpaper.file` when core publishes it, else the
  `~/.config/mars/theme/wallpaper` link with a query made of the topic's fields, so a change
  reloads the same path.
- A new picture is decoded off the GUI thread at the output's pixel size, cropped to cover as
  swaybg's `-m fill`, and crossfaded in on `wallpaperFeel` only once it is ready; the old one is
  then dropped, so one texture is kept at rest and two only while fading. A change during a fade
  waits for the fade and loads only the newest. The surface is shown only once its first picture
  is ready, so an output never shows a frame of nothing.
- One decode per picture and pixel size is shared (`RecolouredPicture.shared`, Qt's pixmap
  cache) by this layer and the output's two lock faces, which used to decode it again each
  (~16 MB apiece at 2880x1800: 45 MB of the idle ui). It can't go stale: core names every new
  picture's file anew, and the fallback link's url carries the topic's fields.
- Legacy mode keeps swaybg.
