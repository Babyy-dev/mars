"""Frecency: how often and how lately something was used, as one number, remembered in a
JSON file under ~/.local/state/mars. Each use counts 1 when it happens and half as much
every HALF_LIFE after; only the last KEPT uses are kept. No GTK."""

import json
import os
import time
from pathlib import Path

HALF_LIFE = 3 * 86400  # s
KEPT = 20
STATE = Path(os.environ.get("XDG_STATE_HOME", Path.home() / ".local/state")) / "mars"


def frecency(stamps: list[float], now: float, half_life: float = HALF_LIFE) -> float:
    return sum(0.5 ** ((now - t) / half_life) for t in stamps)


class Uses:
    """uses.record(key) when it's used; uses.score(key) to rank by. The file is read once
    and written on every record()."""

    def __init__(self, name: str):
        self.path = STATE / f"{name}.json"
        try:
            raw = json.loads(self.path.read_text()).get("uses", {})
            self.uses = {k: [float(t) for t in v][-KEPT:] for k, v in raw.items() if isinstance(v, list)}
        except (OSError, ValueError, AttributeError):
            self.uses = {}

    def score(self, key: str, now: float | None = None) -> float:
        stamps = self.uses.get(key)
        return frecency(stamps, now or time.time()) if stamps else 0.0

    def top(self, n: int) -> list[str]:
        now = time.time()
        return sorted(self.uses, key=lambda k: -self.score(k, now))[:n]

    def record(self, key: str) -> None:
        self.uses.setdefault(key, []).append(time.time())
        self.uses[key] = self.uses[key][-KEPT:]
        try:
            self.path.parent.mkdir(parents=True, exist_ok=True)
            tmp = self.path.with_suffix(".tmp")
            tmp.write_text(json.dumps({"uses": self.uses}))
            tmp.replace(self.path)
        except OSError:
            pass
