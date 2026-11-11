"""The bar's media module's text (panels/bar shows it)."""

from .lyrics import display_names


def bar_label(info: dict) -> str:
    """"Song · Artist", as cleaned up for the panel."""
    title, sub = display_names(info)
    who = sub.split(" · ")[0]
    return f"{title} · {who}" if who else title
