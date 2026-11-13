"""mars-bar: the bar along the top of every monitor (it replaced waybar).

  mars-shell send bar toggle|show|hide   hide it and give its space back (SUPER+SHIFT+SPACE)
  mars-shell send bar recording          the screen recorder started or stopped (the script says)

Left to right: the logo (notifications), the clock (click: the calendar), what's playing (its
title scrolls when it's too long; click: the media panel, middle: play/pause, scroll:
skip), the workspaces (a pill slides to the active one, and follows a three-finger swipe
while it happens), and the status icons, each opening
its panel: a recording in progress (click stops it), VPN (middle: connect/disconnect),
Wi-Fi, sound (right: mute, scroll: volume, with the OSD), Bluetooth, CPU (btop), battery.

It's built at the host's start (host.PRELOAD) and never "opens": the host keeps it up.
Nothing polls. shared/hypr.py follows Hyprland's event socket; sources.py follows iwd (a
signal-level agent: iwd says when the signal crosses a band), BlueZ, the VPN daemon's
file, kernel power uevents and the recorder's pidfile; sound is shared/audio.py's
WirePlumber client, media the MPRIS players (the same feed serves the lock screen's Now
Bar, media/lock.py, so it runs here too).

  panel.py       the bar: a window per monitor, its parts, what each shows
  workspaces.py  the workspace strip and its sliding pill
  sources.py     what the icons show, followed by events (no GTK)
  swipe.py       three-finger swipes, read from the touchpad as they happen (no GTK)
"""
