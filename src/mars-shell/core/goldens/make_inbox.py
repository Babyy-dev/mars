#!/usr/bin/env python3
import json
import random
import sys
import warnings
from pathlib import Path
from types import SimpleNamespace

HERE = Path(__file__).resolve().parent
sys.path.insert(0, str(HERE.parents[2] / "mars-legacy"))
warnings.simplefilter("ignore")

from mars_shell.panels.inbox import bar, client

R = random.Random(20261115)
NAMES = ["WhatsApp", "Telegram", "Signal", "Demo", "Matrix", "aaa", "Zulip"]
STATES = ["starting", "pairing", "connecting", "connected", "logged-out", "password", "weird"]


def service(name: str, props: dict) -> client.Service:
    s = object.__new__(client.Service)
    s.bus_name, s.name, s.props = client.PREFIX + name, name, dict(props)
    return s


def run(svcs: list) -> dict:
    services = object.__new__(client.Services)
    services.by_name = {client.PREFIX + n: service(n, p) for n, p in svcs}
    feed = SimpleNamespace(services=services)
    on, unread, state, tooltip = bar.Feed.view(feed)
    rows = [{"name": s.name, "state": s.state, "unread": s.unread, "pairing_code": s.pairing_code,
             "account": s.account, "call": s.call_now} for s in services.list]
    return {"bar": {"on": on, "unread": unread, "state": state, "tooltip": tooltip}, "rows": rows,
            "total": services.unread}


def props() -> dict:
    p = {}
    if R.random() < 0.85:
        p["State"] = R.choice(STATES)
    if R.random() < 0.8:
        p["Unread"] = R.choice([0, 0, 1, 2, 7, 120, 4294967295])
    if R.random() < 0.3:
        p["PairingCode"] = R.choice(["", "ABCD-EFGH", "hint: pet's name"])
    if R.random() < 0.4:
        p["Account"] = R.choice(["", "+00 0000 000000", "someone.example"])
    if R.random() < 0.3:
        p["Call"] = R.choice([{}, {"id": ""}, {"id": "c1", "chat": "chat-1", "name": "A Person", "state": "ringing",
                                                "incoming": True, "video": False, "since": 0}])
    return p


def main():
    cases = [[], [("WhatsApp", {})], [("WhatsApp", {"State": "connected", "Unread": 0})],
             [("WhatsApp", {"State": "connected", "Unread": 3}), ("Telegram", {"State": "logged-out", "Unread": 2})],
             [("Telegram", {"State": "pairing"}), ("WhatsApp", {"State": "password"})]]
    for _ in range(300):
        cases.append([(n, props()) for n in R.sample(NAMES, R.randint(0, 4))])
    target = HERE / "inbox.jsonl"
    with open(target, "w") as f:
        for svcs in cases:
            f.write(json.dumps({"services": [[n, p] for n, p in svcs], "out": run(svcs)}, ensure_ascii=False,
                               separators=(",", ":")) + "\n")
    print(f"{len(cases)} cases -> {target}", file=sys.stderr)


if __name__ == "__main__":
    main()
