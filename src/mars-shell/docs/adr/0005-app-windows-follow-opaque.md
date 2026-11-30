# App windows draw their own glass and follow Hyprland's `opaque`

An app window (Settings, Store, Files, Inbox, Dictation) paints its see-through ground itself:
GlassFace at `glassAlpha` on a transparent window, blurred by Hyprland. Pictures and text on it
stay solid. Hyprland's window opacity multiplies the whole window, so a wallpaper preview or a
photo would fade with the ground; only the app knows which pixels are ground. Terminals keep
their own background opacity for the same reason.

Hyprland's `opaque` prop only lifts Hyprland's own multiplier, so on its own SUPER+Backspace
seemed to do nothing on these windows. The binding now also sends `custom>>mars-opaque`; core
reads the prop again into `hypr.active`, and the window draws a solid ground while it is set.
Hyprland holds the one on/off state; the window copies it while focused and keeps it after,
since only the focused window's prop is toggled.

Tried and rejected on 2026-12-01: a solid window (`Theme.bg`, then `bg_alt`, no alpha channel)
with Hyprland owning all opacity. The toggle worked, but neither colour felt right, and a
per-app opacity rule faded the pictures and text with the ground.

Layer surfaces (panels, the bar) are not windows and draw their own glass. A window that draws
its own card inside a larger box (`cardOnly`, the file picker) has no full-window glass and opts
out of Hyprland's looks by rule.
