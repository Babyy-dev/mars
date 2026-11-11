"""mars-media: what's playing, in the bar, in a panel under it, and on the lock screen.

  mars-media                 toggle the panel (in mars-shell)
  mars-media waybar          stream the bar module as JSON (and serve the lock screen)
  mars-media play-pause | next | previous
                             act on the player the bar shows (a burst of scroll events
                             on the bar skips only once)

Any MPRIS player counts: browsers, Spotify, mpv with mpv-mpris. The bar and panel show
the player that most recently started playing. Picking another in the panel's tabs
sticks until some player starts playing, or the one picked has nothing left to show.
Players with no track (a browser with nothing playing) get no tab. That choice is kept
in $XDG_RUNTIME_DIR/mars-media-player, so the bar, the panel and the commands above all
act on the same player.

A player is an MPRIS endpoint, and an app can play more than its endpoint describes:
Zen/Firefox, Chromium and Electron apps front only the source that most recently
started playing (one tab of several). Every source still has its own audio stream, named
after what it plays, so the panel follows the streams too (streams.py) and gives each
one its app's endpoint isn't describing a tab of its own. Nothing outside the app can
pause or seek those, so picking one only shows what it is; the bar stays on a player.

Panel: art, title, seek bar, controls, lyrics (LRCLIB; lit word by word as they're
sung where NetEase times each word; while the panel is open they listen to the song and
set their own shift, until you set one: autosync); the art's colour tints it. With
cava installed, soft hills rise from the seek line with the music (One UI's Now Bar).
  Space  play/pause    ←/→  seek 5 s    L  lyrics    [ ]  shift the lyrics
  Esc / click outside  close

Lock screen: One UI's Now Bar, drawn by the bar feed onto the canvas widget of our
hyprlock build (projects/mars-lockcanvas): a pill that springs open into a card, the
wave, the lyrics.

Album art: Firefox/Zen hand over a local file. Spotify and Chromium hand over a URL,
which is downloaded once into ~/.cache/mars-media.

Modules, GTK-free unless said:
  common       paths, the control commands, cover files
  players      MPRIS (Playerctl): which player is shown, where it is in the track, and
               what the players' apps play beyond what they describe
  streams      the audio output streams (pactl), and which process plays each
  lyrics       LRCLIB lookups, NetEase's word timings, and how YouTube titles become song names
  sponsorblock the non-music stretches of a music video
  autosync     the lyrics' own shift, from the words the dictation daemon heard (GLib, no widgets)
  wave         cava's band levels and the hills drawn from them (panel and lock screen)
  bar          the waybar feed (it also runs the lock screen: lock, lockpaint, lockdraw)
  art, place   the panel's cover images and where it hangs (GDK/Pango, no widgets)
  widgets, seek, lyricsview, panel   the GTK panel
"""
