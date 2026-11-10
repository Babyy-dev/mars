"""mars-sound: the Sound panel behind the bar's volume icon (it replaced pavucontrol
there; pavucontrol is still behind Sound Settings…).

  mars-sound          toggle the panel

As on a Mac, in Control Center's sound module:
  Output        the default output's level (the badge mutes it) and the outputs to
                choose from, a check on the one in use; only what's plugged in shows
  Input         the same for the microphone
  Apps          a level for each app playing, while it plays
  Sound Settings…   pavucontrol, for everything else

Everything goes through shared/audio.py, one WirePlumber client in the host (the OSD's
volume keys use it too). It follows changes made anywhere (keys, other apps,
headphones plugged in) while the panel is open; closed, nothing it does runs.

shared/audio.py is the client and shared/audio_endpoints.py what its nodes are to a
person (names, icons, plugged in or not), both without GTK, both shared with the OSD;
widgets.py is the panel's parts, panel.py the panel.
"""
