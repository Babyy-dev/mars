"""The GPU's first pictures into a texture, drawn at startup instead of in an animation.

GTK makes the GPU programs for drawing into a texture (render_texture) the first time it
needs each kind, once per process. Measured 2026-11-13: the Inbox viewer's first blurred
backdrop took 51 ms against 1.5 ms after; Presence's first picture (every panel's opening
spring) about the same. warm(app) draws one small scene with the kinds of things panels
draw (colors, rounded clips, borders, shadows, text, textures, opacity, a shrunk blur)
into a texture, once, while nothing moves (~32 ms), and those first ones then cost what
the later ones do (the backdrop: 3 ms).
"""

import os

from gi.repository import Gdk, GLib, Gsk, Gtk, Graphene

WARM_MS = 3000  # after startup: the bar and the preloaded panels are up by then


def schedule(app: Gtk.Application) -> None:
    GLib.timeout_add(WARM_MS, lambda: GLib.idle_add(warm, app, priority=GLib.PRIORITY_LOW) and False)


def rect(x, y, w, h) -> Graphene.Rect:
    return Graphene.Rect().init(x, y, w, h)


def scene(widget: Gtk.Widget) -> Gsk.RenderNode:
    s = Gtk.Snapshot()
    color = Gdk.RGBA()
    color.parse("#345")
    round_ = Gsk.RoundedRect()
    round_.init_from_rect(rect(4, 4, 40, 30), 8)
    s.append_color(color, rect(0, 0, 64, 64))
    s.push_rounded_clip(round_)
    s.append_color(color, rect(0, 0, 64, 64))
    s.pop()
    s.append_border(round_, [1, 1, 1, 1], [color] * 4)
    s.append_outset_shadow(round_, color, 0, 1, 0, 4)
    pixels = Gdk.MemoryTexture.new(4, 4, Gdk.MemoryFormat.R8G8B8A8, GLib.Bytes.new(bytes(64)), 16)
    s.append_scaled_texture(pixels, Gsk.ScalingFilter.LINEAR, rect(8, 8, 20, 20))
    s.append_scaled_texture(pixels, Gsk.ScalingFilter.TRILINEAR, rect(8, 8, 20, 20))
    s.append_texture(pixels, rect(30, 30, 4, 4))
    s.push_opacity(0.5)
    s.append_layout(widget.create_pango_layout("Warm, 12:34"), color)
    s.pop()
    return s.to_node()


def renderer_like_windows() -> Gsk.Renderer | None:
    """A renderer of the kind GTK gives windows here (GSK_RENDERER, else Vulkan), on no
    window: the GPU device and what it makes are shared by every renderer of the display."""
    kind = os.environ.get("GSK_RENDERER", "vulkan").lower()
    make = {"vulkan": Gsk.VulkanRenderer, "ngl": Gsk.NglRenderer, "gl": Gsk.NglRenderer}.get(kind)
    if make is None:
        return None  # cairo (no GPU) or something new: nothing to warm
    renderer = make()
    try:
        renderer.realize_for_display(Gdk.Display.get_default())
    except GLib.Error:
        return None
    return renderer


def warm(_app: Gtk.Application) -> bool:
    renderer = renderer_like_windows()
    if renderer is None:
        return GLib.SOURCE_REMOVE  # the first animation pays, as before
    plain = scene(Gtk.Label())
    renderer.render_texture(plain, rect(0, 0, 64, 64))
    s = Gtk.Snapshot()
    s.push_blur(4)
    s.scale(1 / 8, 1 / 8)
    s.append_node(plain)
    s.pop()
    renderer.render_texture(s.to_node(), rect(0, 0, 8, 8))
    renderer.unrealize()
    return GLib.SOURCE_REMOVE
