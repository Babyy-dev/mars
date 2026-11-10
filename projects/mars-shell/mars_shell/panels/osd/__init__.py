"""mars-osd: the volume / brightness pop-up, and the other little status pills.

  mars-osd volume up|down|+N|-N|mute      speaker volume (up/down: 5%)
  mars-osd mic mute                       turn the microphone off/on
  mars-osd brightness up|down|+N|-N       screen brightness (up/down: 5%)
  mars-osd player next|previous|play-pause
  mars-osd show ICON TEXT                 a theme icon and a line of text
  mars-osd level ICON N MAX               a level in steps (keyboard backlight)
  mars-osd --daemon                       nothing (the pop-up lives in mars-shell now)

bin/mars-osd hands the words to mars-shell (`mars-shell-send send osd ...`, ~1 ms), whose
OSD panel does the action on its own thread and shows the result, so a held key's
repeats happen in order. Volume and mic skip the thread: they go through the host's
WirePlumber client (shared/audio.py), no subprocess, ~3 ms from key to frame (wpctl's
three runs took 20-35). With no mars-shell running the action still happens
(`python3 -m mars_shell.panels.osd`, through wpctl), with no pop-up. mars-shell builds the pop-up at
startup and never unloads it, so even the first key press shows at once.

The pill is the shared glass near the bottom of the screen, and everything in it moves
on springs, as Apple's do:
  - the bar and its number glide to a new level and settle without overshooting;
    holding a key, they follow smoothly instead of stepping
  - pushing past 0% or 100% stretches the pill toward the push, and it springs back
  - the speaker's waves light up and the sun's rays grow with the level; muting draws
    a slash through the speaker and dims the bar. Camera, microphone and touchpad
    turning off draw the same slash through their icon (and pull it back for on); Fn
    lock's padlock lifts its shackle open and drops it shut. The slash and shackle
    snap there and overshoot a touch, and the icon reacts: turning off (or locking)
    presses it in with a little head-shake, turning on pops it out
It can be touched, too: drag or tap the bar (or scroll on it) to set the level,
dragging past the end stretches the pill like the keys do; tap the speaker to mute.
The bar thickens under the pointer, and the pill stays while it's there. It leaves on
a timer (1.5 s after the last change), never on a key or a click elsewhere, and it
never takes the keyboard.
It rises in and sinks away through shared.motion.Presence; Hyprland fades its layer
(windows.lua) so the blur behind the glass fades with it.

actions.py does the actions (no GTK: the command line uses it too), icons.py draws the
icons that follow a level, pill.py paints the pill, panel.py is the pop-up.
"""
