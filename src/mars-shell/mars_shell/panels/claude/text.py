"""Text helpers for the Claude panel and icon. No GTK."""


def first_line(text: str, most: int = 60) -> str:
    line = " ".join(text.split("\n", 1)[0].split())
    return line if len(line) <= most else line[:most - 1].rstrip() + "…"
