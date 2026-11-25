#!/usr/bin/env python3
import json
import random
import sys
import types
import warnings
from pathlib import Path
from types import SimpleNamespace

HERE = Path(__file__).resolve().parent
sys.path.insert(0, str(HERE))
sys.path.insert(0, str(HERE.parents[2] / "mars-legacy"))
warnings.simplefilter("ignore")

import broadway

from mars_shell.panels.inbox import chats as chatlist
from mars_shell.panels.inbox import panel, switcher, window

R = random.Random(20261115)
OUT = HERE / "inbox_chats.jsonl"
SERVICES = ["WhatsApp", "Telegram"]
NAMES = ["Alice Smith", "Bo Lindqvist", "Weekend Trek", "Mum", "Dev", "Grace Evans", "Office", "Kai", "Lena", "Omar",
         "Peggy", "Quinn", "Frank", "Sam"]


def made_chat(service, i, ts=None):
    chat = {"id": f"c{i}@{service.lower()}", "name": R.choice(NAMES), "service": service,
            "ts": ts if ts is not None else R.choice([0, 100, 200, 200, 300, 400, 500, 500, 600]) + R.randint(0, 2) * 7,
            "unread": R.choice([0, 0, 1, 3, 1200]), "pinned": R.random() < 0.2, "group": R.random() < 0.3,
            "muted": R.random() < 0.2, "marked": R.random() < 0.1, "mentioned": R.random() < 0.15,
            "archived": False, "last": "x", "stranger": R.random() < 0.05}
    return chat


def keys_shown(cl):
    by_widget = {row.widget: k for k, row in cl.rows.items()}
    out = []
    child = cl.get_first_child()
    while child is not None:
        if child in by_widget:
            out.append(list(by_widget[child]))
        else:
            out.append(["heading", child.get_label()])
        child = child.get_next_sibling()
    return out


def list_cases():
    for n in range(250):
        mode = R.choice(["peek", "window", "window", "sectioned"])
        pool = [made_chat(R.choice(SERVICES), i) for i in range(R.randint(1, 14))]
        if mode == "peek":
            cl = chatlist.ChatList(lambda c: None, limit=7, pinned_first=False)
            first = sorted([c for c in pool if R.random() < 0.7], key=lambda c: c.get("ts", 0), reverse=True)
            show = first
        elif mode == "window":
            cl = chatlist.ChatList(lambda c: None)
            first = sorted([c for c in pool if R.random() < 0.7],
                           key=lambda c: (not c.get("pinned"), 0 if c.get("pinned") else -c.get("ts", 0)))
            show = first
        else:
            cl = chatlist.ChatList(lambda c: None)
            a = [c for c in pool if R.random() < 0.4]
            b = [c for c in pool if c not in a and R.random() < 0.4]
            show = [("Waiting for you", a), ("Mentions", b)]
        cl.show(show)
        steps = []
        ts_top = 700
        for _ in range(R.randint(1, 20)):
            r = R.random()
            if r < 0.06:
                service = R.choice(SERVICES)
                cl.drop(service)
                steps.append({"op": "drop", "service": service, "order": keys_shown(cl),
                              "dict": [list(k) for k in cl.rows]})
                continue
            if r < 0.6 and pool:
                chat = dict(R.choice(pool))
            else:
                chat = made_chat(R.choice(SERVICES), R.randint(0, 20))
            r = R.random()
            if r < 0.5:
                ts_top += R.choice([0, 1, 5])
                chat["ts"] = ts_top
            elif r < 0.7:
                chat["ts"] = R.choice([0, 100, 300, 500, 600, ts_top])
            if R.random() < 0.15:
                chat["pinned"] = not chat.get("pinned")
            chat["unread"] = R.choice([0, 1, 2, chat.get("unread", 0)])
            ret = cl.update(chat)
            steps.append({"op": "update", "chat": chat, "ret": ret, "order": keys_shown(cl),
                          "dict": [list(k) for k in cl.rows]})
        yield {"kind": "list", "mode": mode, "show": show, "first": keys_shown(cl) if not steps else None,
               "steps": steps, "rows": {f"{k[0]}/{k[1]}": row.chat for k, row in cl.rows.items()}}


class Rec:
    def __init__(self):
        self.shown = None
        self.badges = None

    def show(self, chats):
        self.shown = chats


class Vacancy:
    def __init__(self):
        self.label, self.visible = None, None

    def set_label(self, text):
        self.label = text

    def set_visible(self, on):
        self.visible = on


def keys(chats):
    if chats and isinstance(chats[0], tuple):
        return [[h, [[c["service"], c["id"]] for c in part]] for h, part in chats]
    return [[c["service"], c["id"]] for c in chats]


def window_cases():
    for _ in range(700):
        view = R.choice(["you", "you", "all", "WhatsApp", "Telegram"])
        query = R.choice(["", "", "", "as"])
        archived = R.random() < 0.15
        limit = R.choice([80, 80, 3, 5, 160])
        answers = []
        for service in R.sample(SERVICES, R.randint(1, 2)):
            n = R.randint(0, min(limit, 9))
            rows = []
            for i in range(n):
                c = made_chat(service, i)
                del c["service"]
                rows.append(c)
            answers.append([service, rows])
        self = SimpleNamespace(asking=1, gathered=[], full=False, limit=limit, pending=len(answers), shown=True,
                               switcher=SimpleNamespace(view=view), search=SimpleNamespace(get_text=lambda q=query: q),
                               archived=archived, chats=Rec(), vacancy=Vacancy(), more=False)
        for service, rows in answers:
            window.InboxWindow.on_chats(self, 1, SimpleNamespace(name=service), [dict(r) for r in rows])
        yield {"kind": "window", "view": view, "query": query, "archived": archived, "limit": limit,
               "answers": answers, "shown": keys(self.chats.shown), "badges": self.chats.badges,
               "vacancy": [self.vacancy.label, self.vacancy.visible], "more": self.more}


def service(name, state, unread, account=""):
    return SimpleNamespace(name=name, state=state, unread=unread, account=account)


STATES = ["connected", "connected", "connecting", "pairing", "password", "logged-out", "starting"]


def services_stub(svcs):
    ordered = sorted(svcs, key=lambda s: s.name)
    return SimpleNamespace(list=ordered, unread=sum(s.unread for s in svcs),
                           get=lambda n: next((s for s in ordered if s.name.lower() == n.lower()), None))


def made_services():
    names = R.sample(["WhatsApp", "Telegram", "Demo", "Matrix", "Signal"], R.randint(0, 4))
    return [service(n, R.choice(STATES), R.choice([0, 0, 1, 4]), R.choice(["", "+00 1", "Work"])) for n in names]


def peek_cases():
    for _ in range(300):
        svcs = made_services()
        gathered = []
        for s in svcs:
            for i in range(R.randint(0, 5)):
                gathered.append(made_chat(s.name, i))
        summary = Vacancy()
        rec = Rec()
        vacant, vacant_text = Vacancy(), Vacancy()
        self = SimpleNamespace(services=services_stub(svcs), gathered=gathered, chats=rec, vacant=vacant,
                               vacant_text=vacant_text, summary=summary)
        self.chats.set_visible = lambda on: None
        self.why_empty = types.MethodType(panel.InboxPanel.why_empty, self)
        self.show_summary = types.MethodType(panel.InboxPanel.show_summary, self)
        panel.InboxPanel.fill(self)
        yield {"kind": "peek", "services": [vars(s) for s in svcs], "gathered": gathered, "shown": keys(rec.shown),
               "empty": vacant_text.label, "summary": summary.label}


def switcher_cases():
    for _ in range(300):
        svcs = made_services()
        for s in svcs:
            if s.name == "Matrix":
                s.name = "Whatsapp"
        stub = SimpleNamespace(services=services_stub(svcs), view=R.choice(["you", "all"] + [s.name for s in svcs]))
        for f in ("accounts", "name", "services_for", "pick"):
            setattr(stub, f, types.MethodType(getattr(switcher.Switcher, f), stub))
        stub.unread = lambda view, st=stub: window.InboxWindow.unread_of(SimpleNamespace(switcher=st), view)
        out = []
        for line in switcher.Switcher.choices(stub):
            if line is None:
                out.append(None)
            else:
                (glyph, name, count), _fn, *current = line
                out.append([glyph, name, count, bool(current)])
        yield {"kind": "switcher", "services": [vars(s) for s in svcs], "view": stub.view, "choices": out}


def main():
    with OUT.open("w") as f:
        for gen in (list_cases, window_cases, peek_cases, switcher_cases):
            for case in gen():
                f.write(json.dumps(case, ensure_ascii=False) + "\n")
    print(f"wrote {OUT}")


if __name__ == "__main__":
    main()
