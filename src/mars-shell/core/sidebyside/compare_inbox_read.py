#!/usr/bin/env python3
import json
import os
import socket
import subprocess
import sys
import tempfile
import time
import types
from pathlib import Path
from types import SimpleNamespace

HERE = Path(__file__).resolve().parent
CORE = HERE.parent
MARS = HERE.parents[2] / "mars-legacy"
BIN = Path(os.environ.get("MARS_CORE_BIN") or Path.home() / ".cache/mars/core-target/release")
REAL = "--real" in sys.argv
TMP = Path(tempfile.mkdtemp(prefix="mars-inbox-read-"))
RUN = TMP / "run"
RUN.mkdir()
BUSCONF = """<!DOCTYPE busconfig PUBLIC "-//freedesktop//DTD D-Bus Bus Configuration 1.0//EN"
 "http://www.freedesktop.org/standards/dbus/1.0/busconfig.dtd">
<busconfig><type>session</type><listen>unix:path={}</listen><auth>EXTERNAL</auth>
<policy context="default"><allow send_destination="*" eavesdrop="true"/><allow eavesdrop="true"/><allow own="*"/></policy>
</busconfig>"""
CHILDREN = []
if not REAL:
    (TMP / "bus.conf").write_text(BUSCONF.format(TMP / "bus"))
    CHILDREN.append(subprocess.Popen(["dbus-daemon", f"--config-file={TMP / 'bus.conf'}", "--nofork", "--nopidfile"],
                                     stdin=subprocess.DEVNULL, stdout=subprocess.DEVNULL, stderr=subprocess.DEVNULL))
    for _ in range(100):
        if (TMP / "bus").exists():
            break
        time.sleep(0.05)
    os.environ["DBUS_SESSION_BUS_ADDRESS"] = f"unix:path={TMP / 'bus'}"
    CHILDREN.append(subprocess.Popen([sys.executable, "-I", str(MARS / "dev/fake_inbox.py")],
                                     env=dict(os.environ, XDG_RUNTIME_DIR=str(RUN)), stdin=subprocess.DEVNULL,
                                     stdout=subprocess.DEVNULL, stderr=subprocess.DEVNULL))
sys.path.insert(0, str(CORE / "goldens"))
sys.path.insert(0, str(MARS))
import warnings
warnings.simplefilter("ignore")
import broadway
from gi.repository import Gio, GLib

from mars_shell.panels.inbox import bar, client, panel, switcher, window
from mars_shell.panels.inbox.chats import ChatList
from mars_shell.panels.inbox.chat.thread import Thread
from mars_shell.panels.inbox.apps.whatsapp.status import StatusBook

client.SHOW_DEMO = True
READ = {"ListChats", "ListArchived", "Members", "GetChat", "ListMessages", "LinkPreview", "Search", "Starred", "Pins",
        "MessageInfo", "ChatInfo", "Topics", "Folders", "ListFolder", "MutedStatuses"} | (set() if REAL else {"Media"})
_call = client.Service.call
KEPT = []


def reading_call(self, method, *args, **kw):
    if method not in READ:
        KEPT.append(method)
        return
    return _call(self, method, *args, **kw)


client.Service.call = reading_call


def spin(secs):
    ctx = GLib.MainContext.default()
    end = time.monotonic() + secs
    while time.monotonic() < end:
        ctx.iteration(False)
        CORE_CLIENT.pump()
        time.sleep(0.005)


def merge(target, patch):
    if not isinstance(patch, dict):
        return patch
    target = dict(target) if isinstance(target, dict) else {}
    for k, v in patch.items():
        if v is None:
            target.pop(k, None)
        else:
            target[k] = merge(target.get(k), v)
    return target


class CoreClient:
    def __init__(self, path):
        self.s = socket.socket(socket.AF_UNIX)
        self.s.connect(str(path))
        self.s.setblocking(False)
        self.buf = b""
        self.topics = {}
        self.send({"t": "hello", "proto": 1, "role": "ctl"})

    def send(self, msg):
        self.s.setblocking(True)
        self.s.sendall((json.dumps(msg) + "\n").encode())
        self.s.setblocking(False)

    def sub(self, topics):
        self.send({"t": "sub", "id": "s", "topics": topics})

    def pump(self):
        try:
            while True:
                chunk = self.s.recv(1 << 20)
                if not chunk:
                    break
                self.buf += chunk
        except BlockingIOError:
            pass
        while b"\n" in self.buf:
            line, self.buf = self.buf.split(b"\n", 1)
            m = json.loads(line)
            t = m.get("t")
            if t == "snap":
                self.topics[m["topic"]] = m["data"]
            elif t == "set":
                self.topics[m["topic"]] = merge(self.topics.get(m["topic"], {}), m["data"])
            elif t == "list":
                rows = list(self.topics.get(m["topic"]) or [])
                for op in m["ops"]:
                    kind = op["op"]
                    if kind == "insert":
                        rows[op["at"]:op["at"]] = op["rows"]
                    elif kind == "remove":
                        del rows[op["at"]:op["at"] + op["n"]]
                    elif kind == "update":
                        rows[op["at"]] = merge(rows[op["at"]], op["set"])
                    elif kind == "move":
                        rows.insert(op["to"], rows.pop(op["from"]))
                    elif kind == "reset":
                        rows = list(op["rows"])
                self.topics[m["topic"]] = rows


class Rec:
    def __init__(self):
        self.label, self.visible = None, None

    def set_label(self, text):
        self.label = text

    def set_visible(self, on):
        self.visible = on

    def get_label(self):
        return self.label


def bind(obj, cls, names):
    for n in names:
        setattr(obj, n, types.MethodType(getattr(cls, n), obj))


def make_peek(services):
    p = SimpleNamespace(services=services, wanted=None, pending=0, listed=set(), gathered=[], asking=0, shown=True,
                        chats=ChatList(lambda c: None, limit=panel.SHOWN, pinned_first=False, badges=True),
                        vacant=Rec(), vacant_text=Rec(), summary=Rec(), pages=SimpleNamespace(current="main"),
                        thread=Thread(on_read=lambda s, c: None))
    p.chats.set_visible = lambda on: None
    bind(p, panel.InboxPanel, ["load", "on_chats", "fill", "why_empty", "show_summary", "on_change"])
    p.go_wanted = lambda: None
    services.watch(p.on_change)
    return p


def make_window(services, view):
    w = SimpleNamespace(services=services, wanted=None, pending=0, gathered=[], asking=0, shown=True, more=False,
                        full=False, limit=window.PAGE, reload_timer=0, archived=False, list_bar=None,
                        search=SimpleNamespace(get_text=lambda: ""), chats=ChatList(lambda c: None), vacancy=Rec(),
                        thread=Thread(on_read=lambda s, c: None), book=StatusBook(lambda: None),
                        viewer=SimpleNamespace(landed=lambda m: None, show_progress=lambda *a: None,
                                               on_failed=lambda *a: None, on_checked=lambda *a: None),
                        stack=SimpleNamespace(get_visible_child_name=lambda: "thread"),
                        accounts_page=SimpleNamespace(refresh=lambda: None))
    w.switcher = SimpleNamespace(services=services, view=view)
    bind(w.switcher, switcher.Switcher, ["accounts", "services_for", "name"])
    w.switcher.set_view = lambda v: setattr(w.switcher, "view", v)
    bind(w, window.InboxWindow, ["load", "on_chats", "on_change", "regather", "in_view", "reload_soon", "unread_of"])
    w.go_wanted = lambda: None
    w.switched = lambda v: None
    w.show_accounts = lambda: None
    services.watch(w.on_change)
    return w


def make_feed(services):
    f = SimpleNamespace(services=services, recent={}, recent_timers={}, last=None,
                        call=SimpleNamespace(show=lambda *a: None, reaction=lambda *a: None),
                        bar_panel=SimpleNamespace(host=SimpleNamespace(dispatch=lambda words: None), each=lambda only: []))
    bind(f, bar.Feed, ["on_change", "ask_recent", "view", "refresh"])
    services.watch(f.on_change)
    return f


THREADS = {}


def route(service, what, args):
    for t in THREADS.values():
        if what == "Message":
            t.on_message(service, args[0], args[1])
        elif what == "Status":
            t.on_status(service, *args)
        elif what == "Deleted":
            t.on_deleted(service, *args)
        elif what == "History":
            t.on_history(service, args[0])
        elif what in ("Activity", "Presence"):
            t.on_presence(service, what, args)
        elif what == "Progress":
            t.on_progress(service, *args)
        elif what == "ChatChanged":
            t.on_chat_changed(service, dict(args[0], service=service.name))


def open_thread(services, service, chat_id):
    s = services.get(service)
    t = Thread(on_read=lambda s, c: None)
    s.chat(chat_id, lambda chat: t.open(s, dict(chat)))
    THREADS[(service, chat_id)] = t


def py_rows(cl):
    by_widget = {row.widget: k for k, row in cl.rows.items()}
    out = []
    child = cl.get_first_child()
    while child is not None:
        if child in by_widget:
            r = cl.rows[by_widget[child]]
            k = by_widget[child]
            out.append({"id": f"{k[0]}/{k[1]}", "name": r.name.get_label(), "line": r.last.get_label(),
                        "when": r.when.get_label(), "count": r.count.get_label() if r.count.get_visible() else None,
                        "muted": r.muted.get_visible(), "pinned": r.pin.get_visible(), "at": r.at.get_visible(),
                        "badge": r.badge_glyph.get_label() if r.badge.get_visible() else None})
        else:
            out.append({"id": f"#heading/{child.get_label()}"})
        child = child.get_next_sibling()
    return out


def core_rows(rows, badges=True):
    out = []
    for r in rows or []:
        if r.get("type") == "chat":
            out.append({"id": r["id"], "name": r["name"], "line": r["line"], "when": r["when"],
                        "count": r["count"] if r["count_shown"] else None, "muted": bool(r.get("muted")),
                        "pinned": bool(r.get("pinned")), "at": bool(r.get("mentioned")), "badge": r.get("badge")})
        elif r.get("type") == "heading":
            out.append({"id": r["id"]})
    return out


SELF_TEST = "--self-test" in sys.argv


def py_thread(t):
    by_widget = {b.widget: mid for mid, b in t.bubbles.items()}
    items, msgs = [], {}
    child = t.list.get_first_child()
    while child is not None:
        if child is t.typing_row:
            items.append(["typing"])
        elif child.has_css_class("day"):
            items.append(["day", child.get_label()])
        elif child.has_css_class("unread-line"):
            items.append(["unread", child.get_label()])
        elif child in by_widget:
            b = t.bubbles[by_widget[child]]
            items.append(["msg", by_widget[child], b.run, [m.message["id"] for m in b.members[1:]] if b.members else None])
        child = child.get_next_sibling()
    for mid, b in t.bubbles.items():
        msgs[mid] = json.loads(json.dumps(b.message))
    if SELF_TEST and items and items[-1][0] == "msg":
        items[-1] = ["msg", items[-1][1], not items[-1][2], items[-1][3]]
    return {"items": items, "messages": msgs, "about": t.about.text(), "more": t.more}


def core_thread(rows, state):
    items, msgs = [], {}
    for r in rows or []:
        kind = r.get("type")
        if kind in ("day", "unread"):
            items.append([kind, r["text"]])
        elif kind == "typing":
            items.append(["typing"])
        else:
            grid = r.get("grid")
            items.append(["msg", r["id"], r["run"], [g["id"] for g in grid] if grid is not None else None])
            for m in [r, *(grid or [])]:
                msgs[m["id"]] = {k: v for k, v in m.items() if k not in ("type", "run", "grid")}
    return {"items": items, "messages": msgs, "about": (state or {}).get("about"), "more": (state or {}).get("more")}


def masked(a, b):
    if isinstance(a, list) and isinstance(b, list):
        if len(a) != len(b):
            return f"lengths {len(a)} vs {len(b)}"
        at = next(i for i, (x, y) in enumerate(zip(a, b)) if x != y)
        return f"index {at}: {masked(a[at], b[at])}"
    if isinstance(a, dict) and isinstance(b, dict):
        return "fields " + ", ".join(sorted(k for k in set(a) | set(b) if a.get(k) != b.get(k)))
    return f"{type(a).__name__} vs {type(b).__name__}" if type(a) is not type(b) else "values"


def diff(label, a, b, out):
    if a != b:
        if REAL:
            out.append(f"{label}: {masked(a, b)}")
        else:
            out.append(f"{label}:\n  core   {json.dumps(a, ensure_ascii=False)}\n  python {json.dumps(b, ensure_ascii=False)}")


CHATS = [("Demo", c) for c in ("alice@demo", "trek@demo", "bo@demo", "mum@demo")]


def compare(step, peek, you, everyone, feed):
    t = CORE_CLIENT.topics
    out = []
    diff(f"{step}: peek", core_rows(t.get("inbox.chats/peek")), py_rows(peek.chats), out)
    empty = [r["text"] for r in t.get("inbox.chats/peek") or [] if r.get("type") == "vacancy"]
    diff(f"{step}: peek empty", empty, [peek.vacant_text.label] if not peek.chats.rows else [], out)
    diff(f"{step}: summary", (t.get("inbox.overview") or {}).get("summary"), peek.summary.label, out)
    for name, w, topic in (("for you", you, "inbox.chats/you"), ("all", everyone, "inbox.chats/all/80")):
        rows = t.get(topic) or []
        diff(f"{step}: {name}", core_rows(rows), py_rows(w.chats), out)
        vac = next((r["text"] for r in rows if r.get("type") == "vacancy"), None)
        diff(f"{step}: {name} vacancy", vac, w.vacancy.label if w.vacancy.visible else None, out)
        diff(f"{step}: {name} more", any(r.get("type") == "more" for r in rows), w.more, out)
    recent = [[r["service"], r["chat"], r["name"], r.get("unread", 0)] for r in t.get("inbox.recent") or []]
    py_recent = [[s, c["id"], c["name"], c.get("unread", 0)] for s, rows in sorted(feed.recent.items()) for c in rows]
    diff(f"{step}: recent", recent, py_recent, out)
    for n, (service, chat) in enumerate(CHATS):
        a = core_thread(t.get(f"inbox.thread/{service}/{chat}"), t.get(f"inbox.chat/{service}/{chat}"))
        b = py_thread(THREADS[(service, chat)])
        name = f"thread {n + 1}" if REAL else chat
        diff(f"{step}: {name} items", a["items"], b["items"], out)
        diff(f"{step}: {name} about", a["about"], b["about"], out)
        diff(f"{step}: {name} more", a["more"], b["more"], out)
        for i, mid in enumerate(sorted(set(a["messages"]) | set(b["messages"]))):
            diff(f"{step}: {name} {f'message {i}' if REAL else mid}", a["messages"].get(mid), b["messages"].get(mid), out)
    return out


def demo(what):
    Gio.bus_get_sync(Gio.BusType.SESSION, None).call_sync("org.mars.Inbox.Demo", "/org/mars/Inbox", "org.mars.Inbox1",
                                                          "Demo", GLib.Variant("(s)", (what,)), None, 0, 5000, None)


def main():
    global CORE_CLIENT, CHATS
    args = [a for a in sys.argv[1:] if not a.startswith("--")]
    rounds = 1 if SELF_TEST else int(args[0]) if args else (6 if REAL else 2)
    d = TMP / "core"
    d.mkdir()
    log = open(TMP / "core.log", "w")
    CHILDREN.append(subprocess.Popen([str(BIN / "mars-core"), "--profile", "test", "--dir", str(d), "--modules", "inbox",
                                      *(["--observe"] if REAL else [])],
                                     stdin=subprocess.DEVNULL, stdout=log, stderr=log, env=os.environ.copy()))
    for _ in range(200):
        if (d / "core.sock").exists():
            break
        time.sleep(0.02)
    CORE_CLIENT = SimpleNamespace(pump=lambda: None)
    for _ in range(100 if not REAL else 0):
        names = Gio.bus_get_sync(Gio.BusType.SESSION, None).call_sync(
            "org.freedesktop.DBus", "/org/freedesktop/DBus", "org.freedesktop.DBus", "ListNames", None, None, 0, 2000,
            None).unpack()[0]
        if "org.mars.Inbox.Demo" in names:
            break
        time.sleep(0.05)
    CORE_CLIENT = CoreClient(d / "core.sock")
    CORE_CLIENT.sub(["inbox.recent", "inbox.overview", "inbox.chats/peek", "inbox.chats/you", "inbox.chats/all/80"])
    services = client.Services()
    peek, you, everyone = make_peek(services), make_window(services, "you"), make_window(services, "all")
    feed = make_feed(services)
    services.watch(route)
    spin(3.0 if REAL else 1.0)
    if REAL:
        CHATS = [tuple(r["id"].split("/", 1)) for r in CORE_CLIENT.topics.get("inbox.chats/peek") or [] if r.get("type") == "chat"][:4]
        print(f"{len(services.list)} services, {len(CHATS)} chats followed", flush=True)
    CORE_CLIENT.sub([f"inbox.{kind}/{s}/{c}" for s, c in CHATS for kind in ("thread", "chat")])
    peek.load()
    you.load()
    everyone.load()
    for s, c in CHATS:
        open_thread(services, s, c)
    steps = ["start", "message", "typing", "idle", "edit", "message", "delete", "ring", "endcall", "connecting", "connect"]
    if REAL:
        steps = ["sample"] * (rounds + 1)
        rounds = 1
    total, diffs, before = 0, [], set()
    try:
        for r in range(rounds):
            for step in steps if r == 0 else steps[1:]:
                if step not in ("start", "sample"):
                    demo(step)
                spin(5.0 if REAL else 4.0)
                label = f"sample {total + 1}" if REAL else f"round {r + 1}, {step}"
                found = compare(label, peek, you, everyone, feed)
                if REAL:
                    now = {f.split(": ", 1)[1] for f in found}
                    found = [f for f in found if f.split(": ", 1)[1] in before]
                    before = now
                total += 1
                diffs += found
                t = CORE_CLIENT.topics
                sizes = [len(t.get(k) or []) for k in ("inbox.chats/peek", "inbox.chats/you", "inbox.chats/all/80", "inbox.recent")]
                sizes += [len(t.get(f"inbox.thread/{s}/{c}") or []) for s, c in CHATS]
                print(f"{label}: {'equal' if not found else f'{len(found)} differences'} "
                      f"(core rows: peek, for you, all, recent, the threads: {sizes})", flush=True)
        for line in diffs:
            print(line)
        kept = sorted(set(KEPT))
        print(f"{total} comparisons, {len(diffs)} differences; the Python's calls kept from the daemons (as core's gate "
              f"keeps them): {kept}")
    finally:
        for c in reversed(CHILDREN):
            c.terminate()
            c.wait(timeout=5)
    if not diffs or SELF_TEST or REAL:
        import shutil
        shutil.rmtree(TMP, ignore_errors=True)
    else:
        print(f"core log: {TMP / 'core.log'}")
    if SELF_TEST:
        print("self-test:", "the comparer saw the difference" if diffs else "FAILED: no difference seen")
        return 0 if diffs else 1
    return 1 if diffs else 0


if __name__ == "__main__":
    sys.exit(main())
