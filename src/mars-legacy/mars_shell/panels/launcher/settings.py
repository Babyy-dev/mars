"""The launcher's settings and devices: what the panels can do, as Things (things.py) named
for how they are right now. No GTK, and nothing of its own running: it reads what the
host already follows (the bar's iwd and BlueZ clients, the WirePlumber client, the media
players) when the launcher opens, and acts through the same calls the panels make.

  Wi-Fi        on/off, join a network you know (one you don't: the Wi-Fi panel asks
               for its password), disconnect
  Bluetooth    on/off, connect/disconnect a paired device ("airpods", "headphones")
  Sound        output device, mute, volume N, microphone
  Display      brightness N, night light
  VPN          connect (where it last was, or a country/city/server), disconnect
  Power        power mode, Personal Hotspot
  Notifications  Do Not Disturb
  Media        play/pause, next, previous (the song is in the row)
  Session      lock, sleep; log out, restart, shut down (Enter twice)
  Panels       open any of them
"""

import threading

from gi.repository import Gio, GLib

from mars_shell.panels.bluetooth.bluez import ADAPTER, DEVICE, kind as bt_kind, prop
from mars_shell.panels.media.common import control
from mars_shell.panels.media.players import PLAYING
from mars_shell.panels.notifications.model import load_dnd
from mars_shell.panels.osd.actions import backlight, read_brightness, set_level as osd_set_level
from mars_shell.panels.power.system import MODES, PROFILE, on_ac, profile_choices, read, set_profile
from mars_shell.panels.session import ACTIONS as SESSION
from mars_shell.panels.vpn.places import key_title, locations, profiles, target
from mars_shell.panels.wifi import hotspot
from mars_shell.shared.audio import Audio
from mars_shell.shared.glyphs import (GLYPH_BRIGHTNESS, GLYPH_BT, GLYPH_BT_OFF, GLYPH_BT_ON, GLYPH_DND,
                                      GLYPH_HOTSPOT, GLYPH_MIC, GLYPH_MIC_OFF, GLYPH_MUTED, GLYPH_NEXT,
                                      GLYPH_NIGHT, GLYPH_PAUSE, GLYPH_PLAY, GLYPH_PREVIOUS, GLYPH_SETTINGS,
                                      GLYPH_VPN, GLYPH_WIFI, GLYPH_WIFI_OFF, GLYPHS_VOLUME)
from mars_shell.shared.hypr import log
from mars_shell.shared.spawn import launch

from .things import Thing

GLYPH_HIBERNATE = "\U000F0717"  # a snowflake: frozen to disk
GLYPH_CHAT = "\U000F0361"       # a speech bubble (the inbox's)

IWD = "net.connman.iwd"
NIGHT_OFF = GLib.get_user_runtime_dir() + "/mars-hyprsunset-off"  # mars-toggle-hyprsunset's
ONE_OF_MANY = 0.9  # a network, a device, a VPN place: under the switch they belong to
PANEL_WEIGHT = 0.85  # a panel: under what you can do right here ("vpn": Connect VPN first)

W_WIFI = "wifi wi-fi wireless internet network wlan"
W_BT = "bluetooth bt wireless"
W_SOUND = "sound audio volume speaker speakers output"
W_MEDIA = "music song media track player playing"
# words for a device by what BlueZ says it is
W_KIND = {"Headphones": "headphones earbuds buds earphones headset audio",
          "Headset": "headset headphones earbuds buds earphones audio",
          "Speaker": "speaker speakers audio", "Mouse": "mouse", "Keyboard": "keyboard",
          "Phone": "phone mobile", "Computer": "computer laptop", "Game Controller": "controller gamepad"}
PANELS = (("wifi", "Wi-Fi", W_WIFI), ("bluetooth", "Bluetooth", W_BT), ("sound", "Sound", W_SOUND),
          ("vpn", "VPN", "vpn tunnel wireguard mullvad proton"),
          ("power", "Battery", "battery power charge charging limit"),
          ("notifications", "Notifications", "notifications history alerts"),
          ("clipboard", "Clipboard History", "clipboard copied paste history"),
          ("emoji", "Emoji", "emoji emoticon kaomoji smiley"),
          ("dictation", "Dictation", "dictation dictate voice speech talk words snippets history copilot"),
          ("messages", "Inbox", "inbox messages chats whatsapp telegram mail chat message"),
          ("session", "Power Menu", "power menu shut down restart log out"))


def already(title: str, kind: str, words: str, glyph: str, verbs: set, key: str, sub: str = "") -> Thing:
    """How something already is, for when you ask for that ("pause" with nothing playing)."""
    return Thing(title, kind, words, glyph=glyph, sub=sub, verbs=verbs, stated=True, key=f"{key}-stated")


class Settings:
    def __init__(self, host):
        self.host = host
        self.places: tuple[list, list[Thing]] = ([], [])  # the VPN servers seen last, and their rows

    def things(self) -> list[Thing]:
        out = []
        for source in (self.wifi, self.bluetooth, self.sound, self.display, self.vpn, self.power,
                       self.notifications, self.media, self.session, self.inbox, self.panels):
            try:
                out += source()
            except Exception as e:  # one broken source mustn't take the others' rows away
                log(f"launcher: {source.__name__}: {e!r}")
        return out

    def bar(self):
        return self.host.panels.get("bar")

    def open_panel(self, name: str) -> None:
        panel = self.host.panel(name)
        if panel is not None:
            panel.show()

    # ── Wi-Fi ──

    def wifi(self) -> list[Thing]:
        bar = self.bar()
        net = bar.network if bar else None
        if net is None or net.manager is None:
            return []
        device_path, device = net.first(f"{IWD}.Device")
        if device is None:
            return []
        conn = net.manager.get_connection()

        def set_powered(on: bool):
            conn.call(IWD, device_path, "org.freedesktop.DBus.Properties", "Set",
                      GLib.Variant("(ssv)", (f"{IWD}.Device", "Powered", GLib.Variant("b", on))),
                      None, Gio.DBusCallFlags.NONE, 5000, None, None)

        if net.kind == "off":
            return [Thing("Turn Wi-Fi On", "Wi-Fi", W_WIFI, lambda: set_powered(True), GLYPH_WIFI[4],
                          verbs={"on"}, key="wifi-power"),
                    Thing("Wi-Fi Is Already Off", "Wi-Fi", W_WIFI, glyph=GLYPH_WIFI_OFF, verbs={"off"},
                          stated=True, key="wifi-stated")]
        now = f"Connected to {net.name}" if net.kind == "connected" else "Not connected"
        out = [Thing("Turn Wi-Fi Off", "Wi-Fi", W_WIFI, lambda: set_powered(False), GLYPH_WIFI_OFF,
                     sub=now, verbs={"off"}, key="wifi-power"),
               Thing("Wi-Fi Is Already On", "Wi-Fi", W_WIFI, glyph=GLYPH_WIFI[4], sub=now, verbs={"on"},
                     stated=True, key="wifi-stated")]
        station_path, _ = net.first(f"{IWD}.Station")
        for obj in net.manager.get_objects():
            nw = obj.get_interface(f"{IWD}.Network")
            if nw is None:
                continue
            path, name = obj.get_object_path(), prop(nw, "Name", "")
            if prop(nw, "Connected", False):
                out.append(Thing(f"Disconnect from {name}", "Wi-Fi", f"{W_WIFI} {name}", glyph=GLYPH_WIFI_OFF,
                                 run=lambda: conn.call(IWD, station_path, f"{IWD}.Station", "Disconnect", None, None,
                                                       Gio.DBusCallFlags.NONE, 5000, None, None),
                                 verbs={"disconnect", "off"}, weight=ONE_OF_MANY + 0.02,  # (the one you're on first)
                                 key=f"wifi:{name}"))
            elif prop(nw, "KnownNetwork") or prop(nw, "Type") == "open":
                out.append(Thing(f"Join {name}", "Wi-Fi", f"{W_WIFI} {name}", glyph=GLYPH_WIFI[4],
                                 run=lambda path=path: conn.call(IWD, path, f"{IWD}.Network", "Connect", None,
                                                                 None, Gio.DBusCallFlags.NONE, 60_000, None, None),
                                 verbs={"connect"}, weight=ONE_OF_MANY, key=f"wifi:{name}"))
            else:  # a password to type: the panel asks for it
                out.append(Thing(f"Join {name}…", "Wi-Fi", f"{W_WIFI} {name}", glyph=GLYPH_WIFI[4],
                                 sub="Asks for its password in the Wi-Fi panel",
                                 run=lambda: self.open_panel("wifi"), verbs={"connect"},
                                 weight=ONE_OF_MANY * 0.95, key=f"wifi:{name}"))
        return out

    # ── Bluetooth ──

    def bluetooth(self) -> list[Thing]:
        bar = self.bar()
        bz = bar.bluetooth.bluez if bar else None
        if bz is None or not bz.running():
            return []
        adapters = bz.objects(ADAPTER)
        if not adapters:
            return []
        adapter_path, adapter = adapters[0]
        powered = prop(adapter, "Powered", False)

        def power(on: bool, then=None):
            bz.set(adapter_path, ADAPTER, "Powered", GLib.Variant("b", on),
                   (lambda _v, err: then() if then and not err else None))

        out = [Thing("Turn Bluetooth Off" if powered else "Turn Bluetooth On", "Bluetooth", W_BT,
                     lambda: power(not powered), GLYPH_BT_OFF if powered else GLYPH_BT,
                     verbs={"off"} if powered else {"on"}, key="bt-power"),
               Thing(f"Bluetooth Is Already {'On' if powered else 'Off'}", "Bluetooth", W_BT,
                     glyph=GLYPH_BT if powered else GLYPH_BT_OFF, verbs={"on"} if powered else {"off"},
                     stated=True, key="bt-stated")]
        for path, dev in bz.objects(DEVICE):
            if not prop(dev, "Paired", False):
                continue
            name = prop(dev, "Alias") or prop(dev, "Name") or "Device"
            what = bt_kind(prop(dev, "Icon"))
            words = f"{W_BT} {name} {W_KIND.get(what, '')}"
            if prop(dev, "Connected", False):
                out.append(Thing(f"Disconnect {name}", "Bluetooth", words, glyph=GLYPH_BT_OFF, sub=what,
                                 run=lambda path=path: bz.call(path, DEVICE, "Disconnect"),
                                 verbs={"disconnect", "off"}, weight=ONE_OF_MANY, key=f"bt:{path}"))
            else:
                def connect(path=path, name=name):
                    def go():
                        bz.call(path, DEVICE, "Connect", done=lambda _v, err: err and launch(
                            "notify-send", "-a", "Bluetooth", f"Couldn't connect {name}", err.message))
                    power(True, go) if not powered else go()
                out.append(Thing(f"Connect {name}", "Bluetooth", words, glyph=GLYPH_BT_ON, sub=what,
                                 run=connect, verbs={"connect", "on"}, weight=ONE_OF_MANY, key=f"bt:{path}"))
        return out

    # ── sound ──

    def sound(self) -> list[Thing]:
        audio = Audio.shared()
        out = []
        volume, muted = audio.level("sink")
        out.append(Thing("Unmute" if muted else "Mute", "Sound", f"{W_SOUND} mute unmute silence quiet",
                         lambda: audio.set_muted("sink", not muted),
                         GLYPHS_VOLUME[2] if muted else GLYPH_MUTED,
                         verbs={"unmute", "on"} if muted else {"mute", "off"}, key="mute"))
        out.append(already("Sound Is Already Muted" if muted else "Sound Isn't Muted", "Sound",
                           f"{W_SOUND} mute unmute", GLYPH_MUTED if muted else GLYPHS_VOLUME[2],
                           {"mute"} if muted else {"unmute"}, "mute"))
        out.append(Thing("Volume", "Sound", f"{W_SOUND} loud louder quieter level",
                         lambda: self.open_panel("sound"), GLYPHS_VOLUME[1],
                         level=lambda: round(audio.level("sink")[0] * 100),
                         set_level=lambda n: audio.set_level("sink", n / 100), key="volume"))
        mic_muted = audio.level("source")[1]
        out.append(Thing("Unmute Microphone" if mic_muted else "Mute Microphone", "Sound",
                         "microphone mic input mute unmute",
                         lambda: audio.set_muted("source", not mic_muted),
                         GLYPH_MIC if mic_muted else GLYPH_MIC_OFF,
                         verbs={"unmute", "on"} if mic_muted else {"mute", "off"}, key="mic"))
        out.append(already("Microphone Is Already Muted" if mic_muted else "Microphone Isn't Muted", "Sound",
                           "microphone mic input mute unmute", GLYPH_MIC_OFF if mic_muted else GLYPH_MIC,
                           {"mute"} if mic_muted else {"unmute"}, "mic"))
        default = audio.default_id("sink")
        for ep in audio.endpoints("sink"):
            if not ep.offered or ep.id == default:
                continue
            out.append(Thing(f"Play Sound on {ep.label}", "Sound", f"{W_SOUND} {ep.label} {ep.icon}",
                             lambda name=ep.name: audio.set_default("sink", name), GLYPHS_VOLUME[2],
                             weight=ONE_OF_MANY, key=f"sink:{ep.name}"))
        return out

    # ── display ──

    def display(self) -> list[Thing]:
        out = []
        if dev := backlight():
            def now():
                level, top = read_brightness(dev)
                return round(100 * level / top) if top else None
            out.append(Thing("Brightness", "Display", "brightness bright screen display dim dimmer brighter",
                             glyph=GLYPH_BRIGHTNESS, level=now,
                             set_level=lambda n: osd_set_level("brightness", n / 100), key="brightness"))
        night_on = not GLib.file_test(NIGHT_OFF, GLib.FileTest.EXISTS)
        out.append(Thing("Turn Night Light Off" if night_on else "Turn Night Light On", "Display",
                         "night light blue warm screen eyes hyprsunset", lambda: launch("mars-toggle-hyprsunset"),
                         GLYPH_NIGHT, verbs={"off"} if night_on else {"on"}, key="night"))
        out.append(already(f"Night Light Is Already {'On' if night_on else 'Off'}", "Display",
                           "night light blue warm", GLYPH_NIGHT, {"on"} if night_on else {"off"}, "night"))
        return out

    # ── VPN ──

    def vpn(self) -> list[Thing]:
        bar = self.bar()
        state = bar.vpn.state if bar else {}
        kind = state.get("alt", "off")
        words = "vpn tunnel wireguard secure private"
        up = kind not in ("off", "")
        out = []
        if up:
            out.append(Thing("Disconnect VPN", "VPN", words, lambda: launch("mars-vpn", "down"), GLYPH_VPN,
                             sub=state.get("tooltip", "").split("\n")[0], verbs={"disconnect", "off"}, key="vpn"))
        else:
            where = target()
            out.append(Thing("Connect VPN", "VPN", words, lambda: launch("mars-vpn", "up"), GLYPH_VPN,
                             sub=key_title(where) if where else "", verbs={"connect", "on"}, key="vpn"))
        out.append(already("VPN Is Already Connected" if up else "VPN Isn't Connected", "VPN", words, GLYPH_VPN,
                           {"connect", "on"} if up else {"disconnect", "off"}, "vpn"))
        return out + self.vpn_places(words)

    def vpn_places(self, words: str) -> list[Thing]:
        """A row per country, city and lone server: a few hundred, grouped and built again
        only when the server list has changed (profiles() hands back the same entries until
        one of its files does)."""
        ps = profiles()
        seen, rows = self.places
        if len(ps) != len(seen) or any(a is not b for a, b in zip(ps, seen)):
            rows = []
            for group in locations(ps):
                provider = group["provider"]
                for c in group["countries"]:
                    rows.append(self.vpn_place(c["key"], c["name"], f"{words} {provider} {c['cc']}", provider))
                    for city in c["cities"]:
                        rows.append(self.vpn_place(city["key"], f"{city['name']}, {c['name']}",
                                                   f"{words} {provider} {c['name']}", provider))
                for p in group["servers"]:
                    rows.append(self.vpn_place(p["name"], p["title"], f"{words} {provider}", provider))
            self.places = (ps, rows)
        return list(rows)

    @staticmethod
    def vpn_place(key: str, name: str, words: str, provider: str) -> Thing:
        return Thing(f"Connect VPN to {name}", "VPN", words, lambda: launch("mars-vpn", "up", key), GLYPH_VPN,
                     sub=provider, verbs={"connect", "on"}, weight=ONE_OF_MANY, key=f"vpn:{key}")

    # ── power ──

    def power(self) -> list[Thing]:
        out = []
        current = read(PROFILE)
        words = "power mode profile battery performance fan"
        # (asked once: each power_supply file is a trip to the embedded controller)
        sub = "While plugged in, the charger keeps Performance" if on_ac() else ""
        for profile in profile_choices():
            if profile == current or profile not in MODES:
                continue
            label, glyph = MODES[profile][:2]
            out.append(Thing(f"{label.title()} Mode", "Power", f"{words} {label} saver low quiet",
                             lambda profile=profile: set_profile(profile), glyph, sub=sub,
                             weight=ONE_OF_MANY, key=f"mode:{profile}"))
        sharing = hotspot.state().get("state") == "on"
        out.append(Thing("Turn Personal Hotspot Off" if sharing else "Turn Personal Hotspot On", "Wi-Fi",
                         "hotspot tether tethering share internet personal access point",
                         lambda: hotspot.systemctl("stop" if sharing else "start", lambda _err: None),
                         GLYPH_HOTSPOT, verbs={"off"} if sharing else {"on"}, key="hotspot"))
        out.append(already(f"Personal Hotspot Is Already {'On' if sharing else 'Off'}", "Wi-Fi",
                           "hotspot tether tethering share", GLYPH_HOTSPOT, {"on"} if sharing else {"off"}, "hotspot"))
        return out

    # ── notifications ──

    def notifications(self) -> list[Thing]:
        on = load_dnd()

        def toggle():
            panel = self.host.panel("notifications")
            if panel is not None:
                panel.set_dnd(not on)
        return [Thing("Turn Do Not Disturb Off" if on else "Turn Do Not Disturb On", "Notifications",
                      "do not disturb dnd notifications focus quiet silence", toggle, GLYPH_DND,
                      verbs={"off"} if on else {"on"}, key="dnd"),
                already(f"Do Not Disturb Is Already {'On' if on else 'Off'}", "Notifications",
                        "do not disturb dnd notifications focus", GLYPH_DND, {"on"} if on else {"off"}, "dnd")]

    # ── media ──

    def media(self) -> list[Thing]:
        bar = self.bar()
        players = bar.players if bar else None
        player = players.current() if players else None
        if player is None:
            return []
        info = players.track(player) or {}
        song = " · ".join(x for x in (info.get("title"), info.get("artist")) if x)
        words = f"{W_MEDIA} {song}"
        playing = player.props.playback_status == PLAYING

        def do(cmd):
            return lambda: threading.Thread(target=control, args=(cmd,), daemon=True).start()
        return [Thing("Pause" if playing else "Play", "Media", f"{words} pause play resume",
                      do("play-pause"), GLYPH_PAUSE if playing else GLYPH_PLAY, sub=song,
                      verbs={"pause"} if playing else {"play"}, key="media"),
                already("Already Playing" if playing else "Already Paused", "Media", f"{words} pause play",
                        GLYPH_PLAY if playing else GLYPH_PAUSE, {"play"} if playing else {"pause"}, "media", sub=song),
                Thing("Next Track", "Media", f"{words} next skip", do("next"), GLYPH_NEXT, sub=song,
                      verbs={"next"}, key="next"),
                Thing("Previous Track", "Media", f"{words} previous back", do("previous"), GLYPH_PREVIOUS,
                      sub=song, verbs={"previous"}, key="previous")]

    # ── session ──

    def session(self) -> list[Thing]:
        words = {"Lock": "lock screen", "Sleep": "sleep suspend", "Log out": "log out logout sign out",
                 "Restart": "restart reboot", "Shut down": "shut down shutdown power off poweroff"}
        out = []
        for label, glyph, command in SESSION:
            harmless = label in ("Lock", "Sleep")  # the rest end what's running: Enter twice
            out.append(Thing(label, "Session", words.get(label, ""), lambda command=command: launch(*command),
                             glyph, confirm="" if harmless else f"{label} now? Enter again to {label.lower()}",
                             key=f"session:{label}"))
        # Hibernate on demand (a flight, a bag for the night): no drain at all while it's off.
        # Only here, not in the CTRL+ALT+DEL menu, so that menu's number keys stay as they are.
        # Where it can't hibernate (no swap file) systemctl just refuses.
        out.append(Thing("Hibernate", "Session", "hibernate hibernation flight plane suspend to disk",
                         lambda: launch("systemctl", "hibernate"), GLYPH_HIBERNATE,
                         confirm="Hibernate now? Enter again to hibernate", key="session:Hibernate"))
        return out

    # ── panels ──

    def inbox(self) -> list[Thing]:
        """ "Message Judy": the latest chats of every inbox service, by name (the bar's
        inbox feed keeps them). Enter opens the chat under the bar, ready to type in."""
        bar = self.bar()
        feed = getattr(bar, "inbox", None)
        out = []
        for service, chats in (feed.recent.items() if feed else ()):
            for chat in chats:
                unread = chat.get("unread", 0)
                out.append(Thing(
                    f"Message {chat['name']}", service, f"message chat text write reply {service} {chat['name']}",
                    lambda service=service, chat=chat: self.host.dispatch(["open", "inbox", service, chat["id"]]),
                    GLYPH_CHAT, sub=f"{unread} unread" if unread else "", weight=ONE_OF_MANY,
                    key=f"chat:{service}:{chat['id']}"))
        return out

    def panels(self) -> list[Thing]:
        return [Thing(f"{title} Settings" if name in ("wifi", "bluetooth", "sound") else title, "Panel",
                      words, lambda name=name: self.open_panel(name), GLYPH_SETTINGS,
                      weight=PANEL_WEIGHT, key=f"panel:{name}")
                for name, title, words in PANELS]
