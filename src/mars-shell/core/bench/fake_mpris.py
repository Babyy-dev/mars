#!/usr/bin/env python3
"""A fake MPRIS player for compare_media.py --fake (on a private bus only): owns
org.mpris.MediaPlayer2.fakeplayer.instance7 ("Mozilla zen"), plays a YouTube track whose
position counts, and every few seconds does something a player does: pauses, plays again,
seeks (with Seeked), goes to the next track, forgets its art and length (as browsers do)."""

import sys
import time

from gi.repository import Gio, GLib

XML = """<node>
<interface name="org.mpris.MediaPlayer2"><property name="Identity" type="s" access="read"/></interface>
<interface name="org.mpris.MediaPlayer2.Player">
  <property name="PlaybackStatus" type="s" access="read"/><property name="Metadata" type="a{sv}" access="read"/>
  <property name="Position" type="x" access="read"/><property name="CanPlay" type="b" access="read"/>
  <property name="CanPause" type="b" access="read"/><property name="CanGoNext" type="b" access="read"/>
  <property name="CanGoPrevious" type="b" access="read"/><property name="CanSeek" type="b" access="read"/>
  <signal name="Seeked"><arg type="x"/></signal>
</interface></node>"""
TRACKS = [("Luis Fonsi - Despacito ft. Daddy Yankee", "LuisFonsiVEVO", "https://www.youtube.com/watch?v=kJQP7kiw5Fk", 282),
          ("Kesariya - Lyrical | Brahmāstra | Ranbir Kapoor | Alia Bhatt | Pritam | Arijit Singh", "Sony Music India",
           "https://www.youtube.com/watch?v=BddP6PYo2gs", 268)]
state = {"track": 0, "status": "Playing", "base": 12.0, "t0": time.time(), "forgot": False}
conn = Gio.bus_get_sync(Gio.BusType.SESSION)
PATH = "/org/mpris/MediaPlayer2"


def pos():
    return state["base"] + (time.time() - state["t0"] if state["status"] == "Playing" else 0)


def meta():
    title, artist, url, length = TRACKS[state["track"]]
    m = {"xesam:title": GLib.Variant("s", title), "xesam:artist": GLib.Variant("as", [artist]),
         "xesam:url": GLib.Variant("s", url)}
    if not state["forgot"]:
        m["mpris:length"] = GLib.Variant("x", length * 1_000_000)
        m["mpris:artUrl"] = GLib.Variant("s", "https://i.ytimg.com/vi/x/hq.jpg")
    return GLib.Variant("a{sv}", m)


def get(_c, _s, _p, iface, prop):
    if prop == "Identity":
        return GLib.Variant("s", "Mozilla zen")
    if prop == "PlaybackStatus":
        return GLib.Variant("s", state["status"])
    if prop == "Metadata":
        return meta()
    if prop == "Position":
        return GLib.Variant("x", int(pos() * 1e6))
    return GLib.Variant("b", True)


info = Gio.DBusNodeInfo.new_for_xml(XML)
for i in info.interfaces:
    conn.register_object(PATH, i, None, get, None)
Gio.bus_own_name_on_connection(conn, "org.mpris.MediaPlayer2.fakeplayer.instance7", 0, None, None)


def changed(props):
    conn.emit_signal(None, PATH, "org.freedesktop.DBus.Properties", "PropertiesChanged",
                     GLib.Variant("(sa{sv}as)", ("org.mpris.MediaPlayer2.Player", props, [])))


STEPS = ["pause", "play", "seek", "next", "forget", "pause", "play"]


def step():
    what = STEPS[step.n % len(STEPS)]
    step.n += 1
    if what in ("pause", "play"):
        state["base"], state["t0"] = pos(), time.time()
        state["status"] = "Paused" if what == "pause" else "Playing"
        changed({"PlaybackStatus": GLib.Variant("s", state["status"])})
    elif what == "seek":
        state["base"], state["t0"] = 120.0, time.time()
        conn.emit_signal(None, PATH, "org.mpris.MediaPlayer2.Player", "Seeked", GLib.Variant("(x)", (120_000_000,)))
    elif what == "next":
        state["track"] = (state["track"] + 1) % len(TRACKS)
        state["base"], state["t0"], state["forgot"] = 0.0, time.time(), False
        changed({"Metadata": meta()})
    elif what == "forget":
        state["forgot"] = True
        changed({"Metadata": meta()})
    return True


step.n = 0
GLib.timeout_add_seconds(int(sys.argv[1]) if len(sys.argv) > 1 else 15, step)
GLib.MainLoop().run()
