"""A stand-in inbox daemon (org.mars.Inbox.Demo) with made-up chats, to drive the shell's
inbox (panels/inbox) through every state without an account: pairing, connecting, signed
out, new messages, edits, deletions, reactions, a call that rings, connects and ends.

  python3 fake_inbox.py            runs it (any mars-shell with the inbox shows it: the dev host, or your own)
  python3 fake_inbox.py do WHAT    pair | connect | connecting | logout | ring | calling | active | endcall |
                                   message | edit | delete | open"""
import sys, time
from gi.repository import Gio, GLib

NAME, PATH, IFACE = "org.mars.Inbox.Demo", "/org/mars/Inbox", "org.mars.Inbox1"
XML = f"""<node><interface name="{IFACE}">
  <method name="ListChats"><arg direction="in" type="u"/><arg direction="in" type="s"/><arg direction="out" type="aa{{sv}}"/></method>
  <method name="GetChat"><arg direction="in" type="s"/><arg direction="out" type="a{{sv}}"/></method>
  <method name="ListMessages"><arg direction="in" type="s"/><arg direction="in" type="x"/><arg direction="in" type="u"/><arg direction="out" type="aa{{sv}}"/></method>
  <method name="Send"><arg direction="in" type="s"/><arg direction="in" type="s"/><arg direction="in" type="s"/><arg direction="out" type="s"/></method>
  <method name="SendFile"><arg direction="in" type="s"/><arg direction="in" type="s"/><arg direction="in" type="s"/><arg direction="out" type="s"/></method>
  <method name="React"><arg direction="in" type="s"/><arg direction="in" type="s"/><arg direction="in" type="s"/></method>
  <method name="MarkRead"><arg direction="in" type="s"/></method>
  <method name="Viewing"><arg direction="in" type="s"/></method>
  <method name="Media"><arg direction="in" type="s"/><arg direction="in" type="s"/><arg direction="out" type="s"/></method>
  <method name="MoreHistory"><arg direction="in" type="s"/></method>
  <method name="Logout"/>
  <method name="StartCall"><arg direction="in" type="s"/></method>
  <method name="Answer"/><method name="HangUp"/>
  <method name="Mute"><arg direction="in" type="b"/></method>
  <method name="Demo"><arg direction="in" type="s"/></method>
  <property name="State" type="s" access="read"/><property name="PairingCode" type="s" access="read"/>
  <property name="Account" type="s" access="read"/><property name="Unread" type="u" access="read"/>
  <property name="Call" type="a{{sv}}" access="read"/>
  <signal name="Message"><arg type="s"/><arg type="a{{sv}}"/></signal>
  <signal name="ChatChanged"><arg type="a{{sv}}"/></signal>
  <signal name="Status"><arg type="s"/><arg type="s"/><arg type="u"/></signal>
  <signal name="Deleted"><arg type="s"/><arg type="s"/></signal>
  <signal name="History"><arg type="s"/></signal>
  <signal name="Open"><arg type="s"/></signal>
</interface></node>"""

if len(sys.argv) > 2 and sys.argv[1] == "do":
    conn = Gio.bus_get_sync(Gio.BusType.SESSION, None)
    conn.call_sync(NAME, PATH, IFACE, "Demo", GLib.Variant("(s)", (sys.argv[2],)), None, 0, 5000, None)
    sys.exit(0)

now = int(time.time())
V = GLib.Variant
def chat_v(c): return {"id": V("s", c["id"]), "name": V("s", c["name"]), "group": V("b", c["group"]), "unread": V("u", c["unread"]),
                       "ts": V("x", c["ts"]), "last": V("s", c["last"]), "muted": V("b", c["muted"]), "archived": V("b", False), "picture": V("s", "")}
def msg_v(m): return {"id": V("s", m["id"]), "sender": V("s", m["sender"]), "name": V("s", m["name"]), "me": V("b", m["me"]), "ts": V("x", m["ts"]),
                      "kind": V("s", m["kind"]), "text": V("s", m["text"]), "quoted": V("s", m.get("quoted", "")), "status": V("u", m.get("status", 1)), "media": V("s", m.get("media", "")), "reactions": V("s", m.get("reactions", ""))}
def m(i, who, me, ago, text, kind="text", **kw): return dict(id=f"m{i}", sender="" if me else who, name="" if me else who, me=me, ts=now - ago, kind=kind, text=text, **kw)
CHATS = [
    dict(id="asha@demo", name="Asha Rao", group=False, unread=2, ts=now - 60, last="Are we still on for Saturday?", muted=False),
    dict(id="trek@demo", name="Weekend Trek", group=True, unread=5, ts=now - 600, last="Dev: I'll bring the stove", muted=True),
    dict(id="bo@demo", name="Bo Lindqvist", group=False, unread=0, ts=now - 86400 * 2, last="You: Photo: the receipt", muted=False),
    dict(id="mum@demo", name="Mum", group=False, unread=0, ts=now - 86400 * 9, last="Voice message", muted=False),
]
MSGS = {
    "asha@demo": [m(1, "Asha Rao", False, 86400 + 4000, "Did you see the *forecast*?"), m(2, "", True, 86400 + 3900, "Yes. Rain till noon, then clear", status=3, reactions="👍 2 ❤️"),
                  m(3, "Asha Rao", False, 86400 + 3800, "ok good"), m(4, "Asha Rao", False, 3700, "Photo", kind="image"),
                  m(5, "", True, 3600, "That ridge looks steep. Here's the route: https://example.org/routes/ridge_loop?v=2", status=3),
                  m(6, "", True, 3590, "😅", status=2), m(7, "Asha Rao", False, 200, "It's fine, _trust me_", quoted="That ridge looks steep. Here's the route"),
                  m(8, "Asha Rao", False, 60, "Are we still on for Saturday?")],
    "trek@demo": [m(1, "Dev", False, 900, "Who has the tent?"), m(2, "Mira Shah", False, 800, "Me. And the big tarp"), m(3, "Mira Shah", False, 790, "Voice message", kind="voice"),
                  m(4, "", True, 700, "I'll do food", status=2), m(5, "Dev", False, 600, "I'll bring the stove")],
    "bo@demo": [m(1, "Bo Lindqvist", False, 86400 * 2 + 100, "Can you send the receipt?"), m(2, "", True, 86400 * 2, "Photo: the receipt", kind="image", status=3)],
    "mum@demo": [m(1, "Mum", False, 86400 * 9, "Voice message", kind="voice")],
}
state = {"State": "connected", "PairingCode": "", "Account": "+00 demo", "call": {}}
conn = None

def props():
    unread = sum(c["unread"] for c in CHATS if not c["muted"])
    call = state["call"]
    call_v = {k: V({"incoming": "b", "video": "b", "muted": "b", "since": "x"}.get(k, "s"), v) for k, v in
              ({"id": "", "chat": "", "name": "", "picture": "", "state": "", "incoming": False, "video": False, "muted": False, "since": 0} | call).items()}
    return {"State": V("s", state["State"]), "PairingCode": V("s", state["PairingCode"]), "Account": V("s", state["Account"]),
            "Unread": V("u", unread), "Call": V("a{sv}", call_v)}

def changed(*names):
    p = props()
    conn.emit_signal(None, PATH, "org.freedesktop.DBus.Properties", "PropertiesChanged",
                     V("(sa{sv}as)", (IFACE, {n: p[n] for n in names}, [])))

def emit(signal, sig, *args): conn.emit_signal(None, PATH, IFACE, signal, V(sig, args))
def chat(cid): return next(c for c in CHATS if c["id"] == cid)

def add(cid, message, unread=True):
    MSGS[cid].append(message); c = chat(cid)
    c["ts"], c["last"] = message["ts"], ("You: " if message["me"] else "") + message["text"]
    c["unread"] = 0 if message["me"] else c["unread"] + (1 if unread else 0)
    emit("Message", "(sa{sv})", cid, msg_v(message)); emit("ChatChanged", "(a{sv})", chat_v(c)); changed("Unread")

def set_call(**call): state["call"] = call; changed("Call")

def demo(what):
    if what == "pair": state.update(State="pairing", PairingCode="2@DEMOdemoDEMOdemo1234567890,abcdefghijklmnopqrstuvwxyz0123456789ABCDEFG=,HIJKLMNOPQRSTUVWXYZ0123456789abcdefghijk=,lmnop"); changed("State", "PairingCode")
    elif what == "connect": state.update(State="connected", PairingCode=""); changed("State", "PairingCode")
    elif what == "connecting": state.update(State="connecting", PairingCode=""); changed("State", "PairingCode")
    elif what == "logout": state.update(State="logged-out", PairingCode=""); changed("State")
    elif what == "ring": set_call(id="c1", chat="asha@demo", name="Asha Rao", state="ringing", incoming=True, since=int(time.time()))
    elif what == "calling": set_call(id="c1", chat="asha@demo", name="Asha Rao", state="calling", since=int(time.time()))
    elif what == "active": set_call(**(state["call"] | {"state": "active", "since": int(time.time()) - 133}))
    elif what == "endcall": set_call()
    elif what == "message": add("asha@demo", m(int(time.time()), "Asha Rao", False, 0, "And bring the good coffee ☕"))
    elif what == "edit": mm = MSGS["asha@demo"][-1]; mm["text"] += " (edited)"; emit("Message", "(sa{sv})", "asha@demo", msg_v(mm))
    elif what == "delete": mm = MSGS["asha@demo"].pop(); emit("Deleted", "(ss)", "asha@demo", mm["id"])
    elif what == "open": emit("Open", "(s)", "asha@demo")

def on_call(_c, _s, _p, _i, method, params, inv):
    a = params.unpack()
    out = None
    if method == "ListChats":
        q = a[1].lower()
        rows = sorted((c for c in CHATS if q in c["name"].lower()), key=lambda c: -c["ts"])[:a[0]]
        out = V("(aa{sv})", ([chat_v(c) for c in rows],))
    elif method == "GetChat":
        c = next((c for c in CHATS if c["id"] == a[0]), None)
        out = V("(a{sv})", (chat_v(c) if c else {},))
    elif method == "ListMessages":
        before = a[1] or 1 << 60
        rows = [x for x in MSGS.get(a[0], []) if x["ts"] <= before][-a[2]:]
        out = V("(aa{sv})", ([msg_v(x) for x in rows],))
    elif method == "Send":
        mid = f"s{int(time.time() * 1000)}"
        q = next((x["text"] for x in MSGS[a[0]] if x["id"] == a[2]), "")
        add(a[0], dict(id=mid, sender="", name="", me=True, ts=int(time.time()), kind="text", text=a[1], status=1, quoted=q))
        GLib.timeout_add(900, lambda: emit("Status", "(ssu)", a[0], mid, 2) or False)
        GLib.timeout_add(2200, lambda: emit("Status", "(ssu)", a[0], mid, 3) or False)
        out = V("(s)", (mid,))
    elif method == "SendFile":
        mid = f"f{int(time.time() * 1000)}"
        add(a[0], dict(id=mid, sender="", name="", me=True, ts=int(time.time()), kind="image", text=("Photo: " + a[2]) if a[2] else "Photo", status=1, media=a[1]))
        out = V("(s)", (mid,))
    elif method == "React":
        mm = next(x for x in MSGS[a[0]] if x["id"] == a[1]); mm["reactions"] = a[2]
        emit("Message", "(sa{sv})", a[0], msg_v(mm))
    elif method == "MarkRead":
        c = chat(a[0]); c["unread"] = 0; emit("ChatChanged", "(a{sv})", chat_v(c)); changed("Unread")
    elif method == "Media": out = V("(s)", ("",))
    elif method == "StartCall":
        c = chat(a[0]); set_call(id="c2", chat=c["id"], name=c["name"], state="calling", since=int(time.time()))
        GLib.timeout_add(2500, lambda: state["call"] and set_call(**(state["call"] | {"state": "connecting"})) or False)
        GLib.timeout_add(4000, lambda: state["call"] and set_call(**(state["call"] | {"state": "active", "since": int(time.time())})) or False)
    elif method == "Answer":
        set_call(**(state["call"] | {"state": "connecting"}))
        GLib.timeout_add(1200, lambda: state["call"] and set_call(**(state["call"] | {"state": "active", "since": int(time.time())})) or False)
    elif method == "HangUp": set_call()
    elif method == "Mute": set_call(**(state["call"] | {"muted": a[0]}))
    elif method == "Logout": demo("logout")
    elif method == "Demo": demo(a[0])
    inv.return_value(out)

def on_get(_c, _s, _p, _i, name): return props()[name]

def on_bus(c, _name):
    global conn
    conn = c
    c.register_object(PATH, Gio.DBusNodeInfo.new_for_xml(XML).interfaces[0], on_call, on_get, None)

import os
open(os.environ["XDG_RUNTIME_DIR"] + "/mars-inbox-fake.pid", "w").write(str(os.getpid()))
Gio.bus_own_name(Gio.BusType.SESSION, NAME, 0, on_bus, None, lambda *_: sys.exit(1))
GLib.MainLoop().run()
