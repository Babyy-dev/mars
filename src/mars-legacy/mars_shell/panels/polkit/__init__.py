"""The polkit authentication agent (it replaced polkit-kde, ~248 MB of Qt for one dialog).

agent.py talks to polkitd (no GTK); panel.py is the password sheet. Registered at the
host's start (host.PRELOAD); if another agent still holds the session (polkit-kde from
a login before this change), it keeps trying every 30 s and takes over when that's gone.
"""
