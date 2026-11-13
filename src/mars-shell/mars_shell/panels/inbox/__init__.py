"""The inbox: messages from every service, in the bar, a peek panel and a window.

The services themselves are not here. Each is a small daemon (src/mars-inbox, one
process per service: WhatsApp first) that keeps the connection, stores the chats, sends the
notifications and offers one interface on the session bus, org.mars.Inbox1. This is only
what shows them, so the shell never learns a protocol, and a daemon runs whether or not
anything is open.

What every app shares is written once; only what one app alone has lives in apps/<app>/.

  client.py     the daemons on the bus: their state, unread counts, chats, messages (no GTK)
  accounts.py   adding and removing a service: its systemd unit (no GTK)
  look.py       the inbox's CSS, glyphs, times, a message's text as markup
  chats.py      ChatList: chats as rows
  bar.py        the bar's icon and unread count (bar/panel.py places it); the launcher's "Message ..." rows
  call.py       the call card under that icon (callvideo.py: its video)
  panel.py      the peek under that icon: the latest chats, answer in place
  window.py     the Inbox window: every chat, search, accounts (linking by QR code)

  chat/         one conversation, the same for every chat app:
    thread.py     Thread: its messages, kept at the bottom, older ones on scrolling up
    bubble.py     Bubble: one message (text, a photo, a voice note played in place, its reactions)
    compose.py    Composer: the field to answer in, and a reply, a file or a reaction riding along
    reactions.py  the emoji to answer with; photo.py, players.py, viewer.py: pictures, sound, video
    find.py, more.py, msginfo.py, cards.py, poll.py, pollform.py, placeform.py, details.py, starred.py

  apps/whatsapp/  what only WhatsApp has: Status (status.py)
  apps/telegram/  what only Telegram has

`dev/fake_inbox.py` (beside mars_shell) is a stand-in daemon with made-up chats: every state
of all this without an account.
"""
