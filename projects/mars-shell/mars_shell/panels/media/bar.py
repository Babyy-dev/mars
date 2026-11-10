"""The bar's media module (waybar's custom/media runs `mars-media waybar`): what's
playing, as JSON, a line per change. The same process serves the lock screen's Now Bar
(lock.py), since it's always running and already follows the players.
"""

import json

from gi.repository import GLib

from .common import GLYPH, clip
from .lyrics import display_names
from .players import PAUSED, PLAYING, Players, coalesced, identity

BAR_CHARS = 32


def bar_label(info: dict) -> str:
    """"Song · Artist", as cleaned up for the panel."""
    title, sub = display_names(info)
    who = sub.split(" · ")[0]
    return f"{title} · {who}" if who else title


def bar_state(players: Players) -> dict:
    player = players.current()
    status = player.props.playback_status if player else None
    info = players.track(player) if player else None
    if not info or not info["title"] or status not in (PLAYING, PAUSED):
        return {"text": "", "class": "none", "tooltip": ""}  # empty text hides the module
    esc = GLib.markup_escape_text
    second = " · ".join(x for x in (info["artist"], info["album"]) if x)
    tooltip = esc(info["title"]) + (f"\n{esc(second)}" if second else "") + f"\n<small>{esc(identity(player))}</small>"
    return {"text": f"{GLYPH} {esc(clip(bar_label(info), BAR_CHARS))}",
            "class": "playing" if status == PLAYING else "paused", "tooltip": tooltip}


def waybar() -> int:
    from .lock import LockCanvas  # (the panel imports bar_state, and needs none of it)
    loop = GLib.MainLoop()
    last = None

    def emit():
        nonlocal last
        lock.update()
        out = json.dumps(bar_state(players), ensure_ascii=False)
        if out != last:
            try:
                print(out, flush=True)
            except BrokenPipeError:
                loop.quit()
            last = out

    update = coalesced(emit)
    players = Players(update, keep_clock=True)
    lock = LockCanvas(players)
    emit()
    loop.run()
    return 0
