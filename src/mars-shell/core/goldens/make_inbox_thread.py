#!/usr/bin/env python3
import json
import os
import random
import sys
import time
import warnings
from pathlib import Path
from types import SimpleNamespace

os.environ["TZ"] = "Europe/Berlin"
time.tzset()
HERE = Path(__file__).resolve().parent
sys.path.insert(0, str(HERE))
sys.path.insert(0, str(HERE.parents[2] / "mars-legacy"))
warnings.simplefilter("ignore")

import broadway

from mars_shell.panels.inbox import look
from gi.repository import Gtk
from mars_shell.panels.inbox.chat import bubble as bubblemod
from mars_shell.panels.inbox.chat import cards
from mars_shell.panels.inbox.chat import thread as threadmod
from styled_text import styled

NOW = 1794729600
look.time = SimpleNamespace(time=lambda: NOW, localtime=time.localtime, strftime=time.strftime, mktime=time.mktime)
R = random.Random(20261115)
OUT = HERE / "inbox_thread.jsonl"
CHAT = "chat@demo"
PEOPLE = [("alice@demo", "Alice Smith"), ("dev@demo", "Dev"), ("grace@demo", "Grace Evans")]


class Service:

    def __init__(self, history):
        self.name = "Demo"
        self.subs = [1]
        self.history = history
        self.calls = []
        self.media_asked = {}

    def messages(self, chat, then, before=0, limit=40):
        self.calls.append(["ListMessages", chat, before, limit])
        top = before if before > 0 else 1 << 62
        rows = [m for m in sorted(self.history, key=lambda m: (m["ts"], m["id"])) if m["ts"] <= top][-limit:]
        then([dict(m) for m in rows])

    def pins(self, chat, then):
        self.calls.append(["Pins", chat])
        then([])

    def viewing(self, chat):
        self.calls.append(["Viewing", chat])

    def more_history(self, chat):
        self.calls.append(["MoreHistory", chat])

    def media(self, chat, message, then, failed=None, asked=False):
        self.calls.append(["MediaAsked" if asked else "Media", chat, message])
        self.media_asked[message] = (then, failed)

    def __getattr__(self, name):
        def call(*args, **kw):
            self.calls.append([name, *[a for a in args if isinstance(a, (str, int, bool))]])
        return call


def message(i, ts, me, who, kind="text", **kw):
    m = {"id": f"m{i:04d}", "sender": "" if me else who[0], "name": "" if me else who[1], "me": me, "ts": ts,
         "kind": kind, "text": kw.pop("text", "hello" if kind == "text" else kind.title()), "status": 1 if not me else 3,
         "media": "", "album": "", "reactions": "", "quoted": "", "gif": False}
    m.update(kw)
    return m


def history(n):
    out = []
    ts = 0
    i = 0
    while len(out) < n:
        ts += R.choice([5, 30, 120, 299, 300, 301, 4000, 30000, 86400, 86400 * 2, 86400 * 300])
        me = R.random() < 0.35
        who = R.choice(PEOPLE)
        r = R.random()
        if r < 0.15:
            album = f"alb{i}"
            for _ in range(R.randint(1, 6)):
                i += 1
                kind = R.choice(["image", "image", "image", "video"])
                out.append(message(i, ts, me, who, kind, album=album, text=R.choice(["", "Photo", "Video", "Photo: cap"]),
                                   reactions=R.choice(["", "", "", "👍 1"]), gif=R.random() < 0.05,
                                   media=R.choice(["", "", "/tmp/made-up.jpg"])))
                ts += R.choice([0, 1, 2])
            continue
        i += 1
        kind = R.choice(["text"] * 8 + ["image", "sticker", "voice", "notice", "video", "deleted", "poll", "document"])
        extra = {}
        if kind == "poll":
            extra = {"options": ["a", "b"], "votes": [R.randint(0, 3), 0], "chosen": [False, False], "voters": ["", ""]}
        if kind in ("image", "sticker", "video"):
            extra["media"] = R.choice(["", "", "/tmp/made-up.webp"])
            extra["gif"] = kind == "video" and R.random() < 0.3
        if R.random() < 0.05:
            extra["for_you"] = True
        out.append(message(i, ts, me, who, kind, **extra))
    out = out[:n]
    shift = NOW - R.choice([0, 60, 3600, 86400 * 2]) - max((m["ts"] for m in out), default=0)
    for m in out:
        m["ts"] += shift
    return out


def snapshot(t, service, since):
    by_widget = {b.widget: mid for mid, b in t.bubbles.items()}
    items = []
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
        else:
            items.append(["?"])
        child = child.get_next_sibling()
    return {"items": items, "more": t.more, "loading": t.loading, "asked_phone": t.asked_phone,
            "calls": service.calls[since:], "about": t.about.text(), "fetching": t.fetching,
            "to_fetch": list(t.to_fetch), "unread": t.chat.get("unread", 0) if t.chat else None}


def scenario():
    n = R.choice([0, 1, 3, 10, 39, 40, 41, 60, 85, 130])
    hist = history(n)
    group = R.random() < 0.5
    chat = {"id": CHAT, "name": "Made Up", "group": group, "unread": R.choice([0, 0, 1, 2, 5, 39, 45, 200]),
            "mentioned": False}
    service = Service(hist)
    read = []
    t = threadmod.Thread(on_read=lambda s, c: service.calls.append(["MarkRead", c["id"]]))
    steps = []
    held_back = []
    if R.random() < 0.3 and len(hist) > 5:
        cut = R.randint(1, len(hist) // 2)
        held_back, service.history = hist[:cut], hist[cut:]
    since = len(service.calls)
    t.open(service, dict(chat))
    steps.append({"op": json.loads(json.dumps(["open", chat, service.history, held_back])), **snapshot(t, service, since)})
    top = max([m["ts"] for m in hist], default=NOW - 600)
    last_items = steps[0]["items"]
    for _ in range(R.randint(0, 25)):
        since = len(service.calls)
        r = R.random()
        known = list(t.bubbles)
        if r < 0.3:
            top = min(NOW, top + R.choice([1, 60, 400]))
            i = 5000 + len(steps)
            kind = R.choice(["text", "text", "image", "notice"])
            me = R.random() < 0.3
            m = message(i, top, me, R.choice(PEOPLE), kind, album=R.choice(["", "", "alb9"]) if kind == "image" else "")
            service.history.append(m)
            t.on_message(service, CHAT, dict(m))
            op = ["message", m]
        elif r < 0.45 and known:
            mid = R.choice(known)
            m = dict(t.bubbles[mid].message)
            what = R.choice(["text", "media", "reactions", "votes", "status"])
            if what == "text":
                m["text"] = m.get("text", "") + " (edited)"
                m["edited"] = True
            elif what == "media":
                m["media"] = "/tmp/fetched.jpg"
            elif what == "reactions":
                m["reactions"] = "❤️ 1"
            elif what == "votes" and m.get("options"):
                m["votes"] = [9, 9]
            else:
                m["status"] = 3
            t.on_message(service, CHAT, m)
            op = ["message", m]
        elif r < 0.55 and known:
            mid = R.choice(known)
            t.on_deleted(service, CHAT, mid)
            op = ["deleted", mid]
        elif r < 0.62 and known:
            mid = R.choice(known)
            status = R.choice([2, 3, 9])
            t.on_status(service, CHAT, mid, status)
            op = ["status", mid, status]
        elif r < 0.7:
            if held_back:
                service.history = held_back + service.history
                held_back = []
            which = R.choice([CHAT, "", "other@demo"])
            t.on_history(service, which)
            op = ["history", which]
        elif r < 0.78:
            t.load_older()
            op = ["older"]
        elif r < 0.86:
            who, name = R.choice(PEOPLE)
            what = R.choice(["typing", "recording", ""])
            t.on_presence(service, "Activity", (CHAT, name, what))
            op = ["activity", name, what]
        elif r < 0.9:
            online = R.random() < 0.5
            at = R.choice([0, NOW - 120, NOW - 90000, NOW - 86400 * 5])
            t.on_presence(service, "Presence", (CHAT, online, at))
            op = ["presence", online, at]
        elif service.media_asked:
            mid = R.choice(sorted(service.media_asked))
            got, failed = service.media_asked.pop(mid)
            if R.random() < 0.7:
                path = f"/tmp/media-{mid}.jpg"
                got(path)
                op = ["fetched", mid, path]
            else:
                failed("gone")
                op = ["fetched", mid, None]
        else:
            continue
        snap = snapshot(t, service, since)
        if snap["items"] == last_items:
            snap["items"] = None
        else:
            last_items = snap["items"]
        steps.append({"op": json.loads(json.dumps(op)), **snap})
    final = {mid: b.message for mid, b in t.bubbles.items()}
    return {"group": group, "steps": steps, "final": final, "first": t.first and t.first["id"],
            "last": t.last and t.last["id"]}


class StandInPicture(Gtk.Box):

    def __init__(self, *_args, **kw):
        super().__init__(**{k: v for k, v in kw.items() if k in ("halign", "valign", "css_classes")})
        self.size = (0, 0)

    def load(self, _path):
        pass


class StandInMoving:

    def __init__(self, _photo):
        pass

    def load(self, _path):
        pass


bubblemod.Photo = cards.Photo = StandInPicture
cards.Map = lambda *_a, **_k: Gtk.Box()
bubblemod.Moving = StandInMoving
B = random.Random(20261116)
TICKS = {look.GLYPH_SENDING: "sending", look.GLYPH_SENT: "sent", look.GLYPH_DELIVERED: "delivered",
         look.GLYPH_FAILED: "failed"}
TEXTS = ["hello", "*bold* and _it_", "Your OTP is 482913", "code 1234 for login", "😀", "😀😀😀", "❤", "ok 😀",
         "https://example.org/a_b", "Photo", "Photo: the *receipt*", "Video: clip", "Document: report.pdf",
         "Document: a note: two", "Voice message", "", "a\nb", "hi @Alice K", "Location", "Contact", "Poll"]


def descendants(widget):
    child = widget.get_first_child()
    while child is not None:
        yield child
        yield from descendants(child)
        child = child.get_next_sibling()


def labels(widget, css):
    return [w for w in descendants(widget) if isinstance(w, Gtk.Label) and w.has_css_class(css)]


def first_label(widget, css):
    found = labels(widget, css) if widget is not None else []
    return found[0].get_label() if found else None


def made_up_message(i):
    kind = B.choice(["text"] * 6 + ["image", "video", "sticker", "voice", "audio", "document", "location", "contact",
                                    "poll", "deleted", "notice"])
    me = B.random() < 0.4
    who = B.choice(PEOPLE + [("x@demo", ""), ("", "")])
    m = message(i, NOW - B.choice([0, 30, 3600, 90000, 86400 * 9]), me, who, kind, text=B.choice(TEXTS))
    m["id"] = B.choice([m["id"]] * 6 + [f"call-{i}", f"sending-{i}"])
    m["status"] = B.choice([0, 1, 2, 3, 9, 5])
    for key, values in [("edited", [True]), ("starred", [True]), ("views", [0, 7, 1234, 98765, 1500000, "1.2K"]),
                        ("reactions", ["👍 2 ❤️", "❤ ❤️ 3", "😂", "👍 1", "☕ 2 ✌ 4"]), ("reacted", ["👍", "❤️", "❤", "☕"]),
                        ("seconds", [0, 5, 42, 61, 3725]), ("size", [0, 900, 99999, 3_100_000]),
                        ("media", ["/tmp/m.jpg"]), ("gif", [True]), ("quoted", ["the one before"]),
                        ("mentions", [["Alice K"], ["Alice K", "Dev"]]), ("mention_ids", [["alice@demo"]]),
                        ("title", ["A title", "report.pdf", "India Gate", "Alice"]),
                        ("url", ["https://www.example.org/x", "example.org/y", "https://maps.example/q"]),
                        ("description", ["What it is", ""]), ("width", [0, 800, 400]), ("height", [0, 600, 300]),
                        ("poster", ["/tmp/p.jpg"]), ("latitude", [0.0, 28.612912345, -33.86785]),
                        ("longitude", [0.0, 77.229512, 151.20732]),
                        ("people", [["Alice\t+1 555 0100\talice@demo"], ["Bo\t\t", "\t+1 555\t"], []]),
                        ("mime", ["application/pdf", "text/plain", "", "application/zip"]), ("pages", [0, 1, 12]),
                        ("options", [["a", "b", "c"], []]), ("votes", [[1, 0, 2], [0, 0, 0], []]),
                        ("chosen", [[True, False, False], []]), ("selectable", [0, 1, 2, 3]),
                        ("buttons", [[[["Yes", ""], ["Site", "https://x.y"]]]])]:
        if B.random() < 0.3:
            m[key] = B.choice(values)
    return m


def shown(m, group, run):
    played = m["kind"] in ("voice", "audio")
    b = bubblemod.Bubble(dict(m), group, run, 48, on_media=lambda *_a: None, on_reply=lambda *_a: None,
                         on_react=lambda *_a: None, on_menu=lambda *_a: [], on_play=lambda *_a: None,
                         on_mention=lambda *_a: None, on_view=lambda *_a: None, on_vote=lambda *_a: None,
                         on_press=lambda *_a: None, on_reacted=lambda *_a: None)
    out = {"message": m, "group": group, "run": run}
    if m["kind"] == "notice":
        return out
    out["rich"] = styled(b.text.get_label()) if b.text.get_visible() else ""
    stamp = b.stamp.get_label()
    if m["me"]:
        stamp, glyph = stamp.rsplit(" ", 1)
        out["ticks"] = "read" if b.stamp.has_css_class("read") else TICKS[glyph]
    out["stamp"] = stamp
    out["big"] = b.bubble.has_css_class("big")
    codes = [w for w in descendants(b.bubble) if isinstance(w, Gtk.Button) and w.has_css_class("code")]
    out["code"] = codes[0].get_label().removeprefix("Copy ") if codes else None
    who = labels(b.bubble, "who")
    out["who"] = who[0].get_label() if who else None
    out["hue"] = next((int(c[4:]) for c in who[0].get_css_classes() if c.startswith("hue-")), None) if who else None
    out["pills"] = [[w.get_label(), w.has_css_class("mine")] for w in descendants(b.bubble)
                    if isinstance(w, Gtk.Button) and w.has_css_class("react")]
    out["length"] = b.text.get_label() if played and b.play_button is not None else None
    badges = [w.get_label() for w in labels(b.bubble, "badge") if w.get_label() != "GIF"]
    out["video_badge"] = badges[0] if badges else None
    if b.poll is not None:
        out["asks"], out["total"] = b.poll.asks.get_label(), b.poll.total.get_label()
    card = b.card
    if card is not None:
        out["wide"] = card.has_css_class("wide")
        out["site"] = first_label(card, "site")
        out["description"] = [w.get_label() for w in labels(card, "description")]
        out["titles"] = [w.get_label() for w in labels(card, "title")]
    return out


def bubbles():
    for i in range(1500):
        yield {"bubble": shown(made_up_message(i), B.random() < 0.5, B.random() < 0.3)}


def main():
    with OUT.open("w") as f:
        for _ in range(200):
            f.write(json.dumps(scenario(), ensure_ascii=False) + "\n")
        for case in bubbles():
            f.write(json.dumps(case, ensure_ascii=False) + "\n")
    print(f"wrote {OUT}")


if __name__ == "__main__":
    main()
