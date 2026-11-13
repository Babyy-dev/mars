"""Notifications: mars-shell is the desktop's notification server (it replaced swaync).

A notification arrives over D-Bus (server.py, org.freedesktop.Notifications 1.2: actions,
markup and links in the body, images, urgency, replace-ids, transient and resident),
pops up as a toast under the bar's left end (toasts.py), and stays in the notification
center (panel.py: SUPER+Q or the bar's logo) until it's dismissed, grouped by app. Do Not
Disturb (the moon in the center's header) keeps toasts away, except critical ones.

Toasts: newest on top, three at most; hovering holds them; click for the app's default
action, right-click or x to dismiss; a one-time code in it gets a "Copy" pill. SUPER+,
puts the newest toast away (it stays in the center), SUPER+SHIFT+, all of them.

model.py (what a notification is, no GTK), server.py (D-Bus, no GTK), card.py (one
notification drawn), toasts.py, panel.py (the center, and what happens to each one).
"""
