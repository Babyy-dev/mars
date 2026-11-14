"""Claude Code sessions in the bar: Clawd beside the logo while any run (orange when one
needs you), a panel listing them, what needs you first (a permission, a question, a
finished turn you haven't seen), then the busy ones, then the rest, and a pop-up when one
asks. A row goes to its session: the chat's tab in VS Code, or the terminal it runs in.

  sessions.py  the sessions, from the files Claude Code keeps per running session, and
               their titles and last steps, from the tail of each one's transcript (no GTK)
  remote.py    the sessions on machines VS Code works on over Remote-SSH, sent from
               there by one ssh connection each (no GTK)
  steps.py     a transcript's step in words ("Run the tests") (no GTK)
  jump.py      going to a session's window (and chat), whether you're in it (no GTK)
  awake.py     the idle sleep waits while one works (and says so on the lock screen)
  clawd.py     Clawd, Claude Code's crab, drawn in the CSS color at any size, and moving
  bar.py       the bar's icon (bar/panel.py places it)
  panel.py     the list
  popup.py     the pop-up when one asks (the panel owns it)

Nothing polls: the sessions directory is watched, and each session's process is held by a
pidfd, which wakes the host the moment it exits. (Another machine's loop looks once a
second, there, and sends only what changed.)"""
