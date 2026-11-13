"""Tap to select a section, like the phone: the paragraph you tapped, or the card / image
around the tap point.

  1. inside a paragraph (tesseract block+paragraph, padded): that paragraph
  2. on a flat background (a card, a panel): the area of that color around the tap, which
     is the card with its content
  3. on detailed content (a photo, an icon): the connected area of detail around the tap

Works on a small copy of the screen (360px wide) so the flood fill is fast in pure Python.
"""

from PIL import Image, ImageChops, ImageFilter

from .ocr import Word

SMALL_W = 360
FLAT_TOL = 14      # per-pixel difference (grayscale of the RGB difference) still "same color"
DETAIL_EDGE = 22   # edge strength that counts as detail
MIN_AREA, MAX_AREA = 0.0025, 0.55  # of the screen: smaller is noise, bigger is "the whole window"
MIN_SIDE = 20      # doc px


class SectionFinder:
    def __init__(self, image: Image.Image, doc_w: int, doc_h: int):
        self.doc_w, self.doc_h = doc_w, doc_h
        sh = round(image.height * SMALL_W / image.width)
        self.small = image.resize((SMALL_W, sh), Image.BILINEAR).convert("RGB")
        self.w, self.h = SMALL_W, sh
        self.k = SMALL_W / doc_w  # doc -> small
        gray = self.small.convert("L")
        edges = gray.filter(ImageFilter.FIND_EDGES).point(lambda v: 255 if v > DETAIL_EDGE else 0)
        self.detail = edges.filter(ImageFilter.MaxFilter(5)).tobytes()  # dilated: connect nearby detail

    def find(self, x: float, y: float, words: list[Word]) -> tuple[float, float, float, float] | None:
        """Section around doc point (x, y) as (x, y, w, h) in doc coords, or None."""
        for box in [*self.paragraphs_at(x, y, words), self.region_at(x, y)]:
            if box and self.usable(box):
                return box
        return None

    def usable(self, box) -> bool:
        _x, _y, bw, bh = box
        area = bw * bh / (self.doc_w * self.doc_h)
        return MIN_AREA <= area <= MAX_AREA and bw >= MIN_SIDE and bh >= MIN_SIDE

    @staticmethod
    def paragraphs_at(x, y, words, pad=8) -> list[tuple[float, float, float, float]]:
        """Paragraphs around the point, best first: ones it's really inside before ones it's
        only near (within pad), smaller before bigger. A tiny neighbour (a line number) must
        not hide the paragraph you tapped, so the caller tries them in order."""
        hits = []
        for x0, y0, x1, y1 in paragraphs(words):
            if x0 - pad <= x <= x1 + pad and y0 - pad <= y <= y1 + pad:
                inside = x0 <= x <= x1 and y0 <= y <= y1
                hits.append((not inside, (x1 - x0) * (y1 - y0), (x0 - pad, y0 - pad, x1 - x0 + 2 * pad, y1 - y0 + 2 * pad)))
        return [box for *_key, box in sorted(hits)]

    def region_at(self, x, y):
        sx, sy = min(max(int(x * self.k), 0), self.w - 1), min(max(int(y * self.k), 0), self.h - 1)
        if self.is_flat(sx, sy):
            c0 = self.small.getpixel((sx, sy))
            diff = ImageChops.difference(self.small, Image.new("RGB", self.small.size, c0)).convert("L")
            mask = diff.point(lambda v: 255 if v <= FLAT_TOL else 0).tobytes()
        else:
            mask = self.detail
        box = self.flood(mask, sx, sy)
        if not box:
            return None
        x0, y0, x1, y1 = (v / self.k for v in box)
        return x0, y0, x1 - x0, y1 - y0

    def is_flat(self, sx, sy, r=2) -> bool:
        c0 = self.small.getpixel((sx, sy))
        for dy in range(-r, r + 1):
            for dx in range(-r, r + 1):
                px, py = sx + dx, sy + dy
                if 0 <= px < self.w and 0 <= py < self.h:
                    c = self.small.getpixel((px, py))
                    if sum(abs(a - b) for a, b in zip(c, c0)) > FLAT_TOL * 2:
                        return False
        return True

    def flood(self, mask: bytes, sx: int, sy: int):
        """Bounding box (x0, y0, x1, y1), small coords, of the 4-connected mask area at (sx, sy)."""
        w, h = self.w, self.h
        start = sy * w + sx
        if not mask[start]:
            return None
        seen = bytearray(w * h)
        seen[start] = 1
        stack = [start]
        x0 = x1 = sx
        y0 = y1 = sy
        while stack:
            i = stack.pop()
            y, x = divmod(i, w)
            if x < x0: x0 = x
            elif x > x1: x1 = x
            if y < y0: y0 = y
            elif y > y1: y1 = y
            for n, ok in ((i - 1, x > 0), (i + 1, x < w - 1), (i - w, y > 0), (i + w, y < h - 1)):
                if ok and not seen[n] and mask[n]:
                    seen[n] = 1
                    stack.append(n)
        return x0, y0, x1 + 1, y1 + 1


def runs(words: list[Word]) -> list[list]:
    """Visual lines [x0, y0, x1, y1, h, words]: tesseract lines split at big horizontal gaps
    (it sometimes joins two columns into one line)."""
    out, prev = [], None
    for w in words:
        if prev is None or w.line != prev.line or w.x - out[-1][2] > 2.5 * max(w.h, prev.h) or w.x < prev.x:
            out.append([w.x, w.y, w.x + w.w, w.y + w.h, w.h, [w]])
        else:
            b = out[-1]
            b[1], b[2], b[3], b[4] = min(b[1], w.y), max(b[2], w.x + w.w), max(b[3], w.y + w.h), max(b[4], w.h)
            b[5].append(w)
        prev = w
    return out


def paragraph_groups(words: list[Word]) -> list[tuple[list[float], list[Word]]]:
    """Visual paragraphs ([x0, y0, x1, y1], words in reading order): a line joins the paragraph
    right above it when the gap is under ~0.8 of a line, they overlap horizontally, and the text
    size is about the same. Tesseract's own paragraphs are too coarse on UIs (a whole sidebar
    comes back as one)."""
    paras: list[list] = []  # x0, y0, x1, y1, last line h, last line x0, x1, bottom, words
    for x0, y0, x1, y1, h, ws in sorted(runs(words), key=lambda r: (r[1], r[0])):
        best = None
        for p in paras:
            gap = y0 - p[7]
            overlap = min(x1, p[6]) - max(x0, p[5])
            if -0.3 * h <= gap <= 0.8 * max(h, p[4]) and overlap > 0 and 0.6 < h / p[4] < 1.6:
                if best is None or gap < y0 - best[7]:
                    best = p
        if best:
            best[0], best[2], best[3] = min(best[0], x0), max(best[2], x1), max(best[3], y1)
            best[4], best[5], best[6], best[7] = h, x0, x1, y1
            best[8].extend(ws)
        else:
            paras.append([x0, y0, x1, y1, h, x0, x1, y1, list(ws)])
    return [(p[:4], p[8]) for p in paras]


def paragraphs(words: list[Word]) -> list[list[float]]:
    return [box for box, _ in paragraph_groups(words)]


def sample_colors(image: Image.Image, box_px) -> tuple[tuple, tuple]:
    """(background, text) colors of a paragraph: the median of a thin ring around the box, and
    the pixel inside it that stands out most from that background."""
    W, H = image.size
    x0, y0, x1, y1 = (int(v) for v in box_px)
    x0, y0, x1, y1 = max(x0, 0), max(y0, 0), min(x1, W), min(y1, H)
    ring = []
    for b in ((x0, max(y0 - 4, 0), x1, y0), (x0, y1, x1, min(y1 + 4, H)),
              (max(x0 - 4, 0), y0, x0, y1), (x1, y0, min(x1 + 4, W), y1)):
        if b[2] > b[0] and b[3] > b[1]:
            ring.extend(image.crop(b).getdata())
    if not ring:
        ring = list(image.crop((x0, y0, x1, y1)).resize((8, 8)).getdata())
    bg = tuple(sorted(c[i] for c in ring)[len(ring) // 2] for i in range(3))
    inner = image.crop((x0, y0, x1, y1))
    inner = inner.resize((max(1, min(inner.width, 160)), max(1, min(inner.height, 40))))
    px = sorted(inner.getdata(), key=lambda c: sum(abs(a - b) for a, b in zip(c, bg)))
    fg = px[int(len(px) * 0.95)] if px else (255 - bg[0], 255 - bg[1], 255 - bg[2])
    return bg, fg
