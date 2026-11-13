"""QrCode: a QR code drawn in the panel's own shapes (rounded dots, rounded corner marks) in
its CSS color, so it sits on a tile of the theme instead of a pasted-in picture. The modules
come from qrencode; zbar and phone cameras read the rounded shapes as long as the contrast
holds, so the tile behind it must be light and the color dark (look.py's .qrtile)."""

import subprocess

from gi.repository import Graphene, Gsk, Gtk

TARGET = 160    # px, about: each module is a whole number of px, so the code is a little less
DOT = 0.86      # a module's dot, of its cell
DOT_ROUND = 0.32
EYE = 7         # the corner marks are 7 modules


_rows: dict[str, list[list[bool]]] = {}  # text -> modules: the same code is asked for again
#                                           (shown again, enlarged), and qrencode is a subprocess
ROWS_KEPT = 8


def matrix(text: str) -> list[list[bool]] | None:
    rows = _rows.get(text)
    if rows is None and (rows := encode(text)) is not None:
        if len(_rows) >= ROWS_KEPT:
            del _rows[next(iter(_rows))]
        _rows[text] = rows
    return rows


def encode(text: str) -> list[list[bool]] | None:
    try:
        out = subprocess.run(["qrencode", "-t", "ASCII", "-m", "0", "-l", "M", "-o", "-", text],
                             capture_output=True, text=True, timeout=5, check=True).stdout
    except (OSError, subprocess.SubprocessError):
        return None
    rows = [[line[i] == "#" for i in range(0, len(line), 2)] for line in out.splitlines() if line]
    return rows if rows and all(len(r) == len(rows) for r in rows) else None


def rounded(x: float, y: float, size: float, radius: float) -> Gsk.RoundedRect:
    # each struct kept in a name: a chained Thing().init(...) returns a pointer into a
    # temporary PyGObject may free first, and the path gets garbage
    rect = Graphene.Rect()
    rect.init(x, y, size, size)
    rr = Gsk.RoundedRect()
    rr.init_from_rect(rect, radius)
    return rr


class QrCode(Gtk.Widget):
    __gtype_name__ = "MarsQrCode"

    def __init__(self, scale: int = 1, target: int = TARGET, **kw):
        """scale: that many times `target` px (the lightbox's copy), each module still whole px."""
        super().__init__(css_classes=["qr"], **kw)
        self.scale, self.target = scale, target
        self.text = None
        self.rows = None
        self.path = None

    def set_text(self, text: str) -> bool:
        """False if qrencode couldn't make it. The same text again changes nothing."""
        if text == self.text and self.rows is not None:
            return True
        self.text, self.rows = text, matrix(text)
        self.path = None
        self.queue_resize()
        return self.rows is not None

    def cell(self) -> int:
        return max(1, self.target // len(self.rows)) * self.scale if self.rows else 0

    def do_measure(self, _orientation, _for_size):
        size = self.cell() * len(self.rows) if self.rows else 0
        return size, size, -1, -1

    def build(self) -> Gsk.Path:
        n, m = len(self.rows), self.cell()
        b = Gsk.PathBuilder.new()
        eyes = [(0, 0), (n - EYE, 0), (0, n - EYE)]
        for ex, ey in eyes:
            x, y = ex * m, ey * m
            b.add_rounded_rect(rounded(x, y, EYE * m, 2.2 * m))           # the ring: outer...
            b.add_rounded_rect(rounded(x + m, y + m, (EYE - 2) * m, 1.4 * m))  # ...less inner (even-odd)
            b.add_rounded_rect(rounded(x + 2 * m, y + 2 * m, 3 * m, 1.0 * m))
        d = DOT * m
        inset = (m - d) / 2
        for r, row in enumerate(self.rows):
            for c, dark in enumerate(row):
                if dark and not any(ex <= c < ex + EYE and ey <= r < ey + EYE for ex, ey in eyes):
                    b.add_rounded_rect(rounded(c * m + inset, r * m + inset, d, DOT_ROUND * d))
        return b.to_path()

    def do_snapshot(self, snap) -> None:
        if not self.rows:
            return
        if self.path is None:
            self.path = self.build()
        snap.append_fill(self.path, Gsk.FillRule.EVEN_ODD, self.get_color())
