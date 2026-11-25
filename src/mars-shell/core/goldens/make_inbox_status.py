#!/usr/bin/env python3
import json
import os
import random
import sys
import time
import warnings
from pathlib import Path
from types import SimpleNamespace

os.environ["TZ"] = "Asia/Kolkata"
time.tzset()
HERE = Path(__file__).resolve().parent
sys.path.insert(0, str(HERE.parents[2] / "mars-legacy"))
warnings.simplefilter("ignore")

from mars_shell.panels.inbox import look
from mars_shell.panels.inbox.apps.whatsapp import status

NOW = 1794729600
CLOCK = SimpleNamespace(time=lambda: NOW, localtime=time.localtime, strftime=time.strftime, mktime=time.mktime)
look.time = CLOCK
status.time = CLOCK
R = random.Random(20261115)
OUT = HERE / "inbox_status.jsonl"
SENDERS = ["alice@demo", "bo@demo", "dev@demo", "grace@demo", "kai@demo", ""]
NAMES = ["Alice Smith", "Bo", "", "Grace Evans", "  ", "Kai Lindqvist Jr"]


def post(i):
    sender = R.choice(SENDERS)
    me = sender == "" or R.random() < 0.1
    return {"id": f"st{i}", "sender": "" if me else sender, "name": "" if me else R.choice(NAMES), "me": me,
            "ts": NOW - R.choice([0, 30, 600, 3599, 3600, 40000, 86399, 86400, 86401, 90000]) - R.randint(0, 5),
            "kind": R.choice(["text", "image", "video", "deleted", "text"]), "status": R.choice([0, 1, 2, 3, 3])}


def person_out(p):
    mine = p.me
    short = "You" if mine else p.name.split()[0] if p.name.split() else p.name
    when = status.ago(p.latest)
    muted = " · muted" if p.muted else ""
    tip = f"My status · {when}" if mine else f"{p.name} · {when}{muted}"
    return {"service": p.service.name, "sender": p.sender, "me": p.me, "name": p.name, "picture": p.picture,
            "muted": p.muted, "unseen": p.unseen, "latest": p.latest, "first_unseen": p.first_unseen(),
            "posts": [x["id"] for x in p.posts], "short": short, "tooltip": tip}


def case():
    services = [SimpleNamespace(name=n) for n in R.sample(["WhatsApp", "Demo"], R.randint(1, 2))]
    book = status.StatusBook(lambda: None)
    ops = []
    for s in services:
        rows = [post(i) for i in range(R.randint(0, 12))]
        book.got(s, rows)
        ops.append(["got", s.name, rows])
        muted = [x for x in SENDERS if x and R.random() < 0.2]
        book.got_muted(s, muted)
        ops.append(["muted", s.name, muted])
        for sender in SENDERS:
            if sender and R.random() < 0.4:
                face = (R.choice(["Alice S.", "", "Dev Brown"]), R.choice(["", "/tmp/face.jpg"]))
                book.faces[(s.name, sender)] = face
                ops.append(["face", s.name, sender, list(face)])
    for i in range(R.randint(0, 6)):
        s = R.choice(services)
        if R.random() < 0.6:
            m = post(100 + i)
            book.on_message(s, "status@broadcast", m)
            ops.append(["message", s.name, m])
        else:
            mid = f"st{R.randint(0, 12)}"
            book.on_deleted(s, "status@broadcast", mid)
            ops.append(["deleted", s.name, mid])
    return {"ops": ops, "people": [person_out(p) for p in book.people()]}


def main():
    with OUT.open("w") as f:
        for _ in range(400):
            f.write(json.dumps(case(), ensure_ascii=False) + "\n")
    print(f"wrote {OUT}")


if __name__ == "__main__":
    main()
