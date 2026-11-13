"""The inbox daemons, as the shell sees them: every `org.mars.Inbox.<Service>` on the
session bus (projects/mars-inbox, one small process per service), each with the same
interface, org.mars.Inbox1. No GTK.

Nothing polls: a daemon coming or going is the bus's NameOwnerChanged, and what it holds
changing is its own signals. A call's answer comes back on the main loop (`then`), so
nothing here ever waits on a daemon.
"""

import sys

from gi.repository import Gio, GLib

PREFIX = "org.mars.Inbox."
PATH = "/org/mars/Inbox"
IFACE = "org.mars.Inbox1"
PROPS = "org.freedesktop.DBus.Properties"
DBUS = "org.freedesktop.DBus"
CALL_MS = 20_000  # a send waits on the network
UPLOAD_MS = 300_000  # and a file on its upload

# State, as the daemons say it
STARTING, PAIRING, CONNECTING, CONNECTED, LOGGED_OUT = "starting", "pairing", "connecting", "connected", "logged-out"


def log(msg: str) -> None:
    print(f"mars-shell: inbox: {msg}", file=sys.stderr, flush=True)


class Service:
    """One daemon. `props` are its properties as they stand (State, Unread, PairingCode,
    Account); chats and messages are asked for when something shows them."""

    def __init__(self, conn: Gio.DBusConnection, bus_name: str, changed):
        self.conn, self.bus_name, self.changed = conn, bus_name, changed
        self.name = bus_name[len(PREFIX):]  # "WhatsApp"
        self.props = {}
        self.subs = [
            conn.signal_subscribe(bus_name, PROPS, "PropertiesChanged", PATH, IFACE,
                                  Gio.DBusSignalFlags.NONE, self.on_props),
            conn.signal_subscribe(bus_name, IFACE, None, PATH, None, Gio.DBusSignalFlags.NONE, self.on_signal),
        ]
        self.listeners = []  # fn(service, signal, args)
        conn.call(bus_name, PATH, PROPS, "GetAll", GLib.Variant("(s)", (IFACE,)), None,
                  Gio.DBusCallFlags.NONE, CALL_MS, None, self.on_all)

    def close(self) -> None:
        for sub in self.subs:
            self.conn.signal_unsubscribe(sub)
        self.subs = []

    # ── what it says ──

    @property
    def state(self) -> str:
        return self.props.get("State", STARTING)

    @property
    def unread(self) -> int:
        return int(self.props.get("Unread", 0))

    @property
    def pairing_code(self) -> str:
        return self.props.get("PairingCode", "")

    @property
    def call_now(self) -> dict:
        """The call there is right now ({} for none): id, chat, name, picture, state,
        incoming, video, muted, since."""
        call = self.props.get("Call", {})
        return call if call.get("id") else {}

    def start_call(self, chat: str, failed=None) -> None:
        self.call("StartCall", "(s)", (chat,), failed=failed)

    @property
    def account(self) -> str:
        return self.props.get("Account", "")

    def on_all(self, conn, result) -> None:
        try:
            self.props = conn.call_finish(result).unpack()[0]
        except GLib.Error as e:
            log(f"{self.name}: {e.message}")
            return
        self.changed(self, "props", None)

    def on_props(self, _conn, _sender, _path, _iface, _signal, params) -> None:
        _iface_name, changed, invalidated = params.unpack()
        self.props.update(changed)
        for name in invalidated:
            self.props.pop(name, None)
        self.changed(self, "props", None)

    def on_signal(self, _conn, _sender, _path, _iface, signal, params) -> None:
        args = params.unpack()
        self.changed(self, signal, args)

    # ── what it does ──

    def call(self, method: str, signature: str | None, args: tuple, then=None, failed=None,
             timeout: int = CALL_MS, all_out: bool = False) -> None:
        """then(result) with the method's (one) return value (all_out: all of them, as a
        tuple); failed(message) otherwise."""
        def done(conn, result):
            try:
                out = conn.call_finish(result).unpack()
            except GLib.Error as e:
                message = Gio.DBusError.get_remote_error(e) and e.message.split(": ", 1)[-1] or e.message
                log(f"{self.name}.{method}: {message}")
                if failed:
                    failed(message)
                return
            if then:
                then(out if all_out else out[0] if out else None)
        self.conn.call(self.bus_name, PATH, IFACE, method, GLib.Variant(signature, args) if signature else None,
                       None, Gio.DBusCallFlags.NONE, timeout, None, done)

    def chats(self, then, limit: int = 50, search: str = "") -> None:
        self.call("ListChats", "(us)", (limit, search), then)

    def chat(self, chat: str, then) -> None:
        """One chat by its id; an empty dict if the daemon doesn't know it."""
        self.call("GetChat", "(s)", (chat,), then)

    def messages(self, chat: str, then, before: int = 0, limit: int = 40) -> None:
        self.call("ListMessages", "(sxu)", (chat, before, limit), then)

    def send(self, chat: str, text: str, then=None, failed=None, reply_to: str = "") -> None:
        self.call("Send", "(sss)", (chat, text, reply_to), then, failed)

    def send_file(self, chat: str, path: str, caption: str = "", then=None, failed=None) -> None:
        self.call("SendFile", "(sss)", (chat, path, caption), then, failed, timeout=UPLOAD_MS)

    def react(self, chat: str, message: str, emoji: str) -> None:
        """Answer a message with an emoji ("" takes yours back)."""
        self.call("React", "(sss)", (chat, message, emoji))

    def edit(self, chat: str, message: str, text: str, failed=None) -> None:
        """Change the text of one of your own messages."""
        self.call("Edit", "(sss)", (chat, message, text), failed=failed)

    def delete(self, chat: str, message: str, everyone: bool, failed=None) -> None:
        """Delete a message: for everyone, or from your own devices only."""
        self.call("Delete", "(ssb)", (chat, message, everyone), failed=failed)

    def forward(self, chat: str, message: str, to: str, then=None, failed=None) -> None:
        self.call("Forward", "(sss)", (chat, message, to), then, failed, timeout=UPLOAD_MS)

    def typing(self, chat: str, what: str) -> None:
        """What you are doing in the chat: "typing", "recording", or "" for neither."""
        self.call("Typing", "(ss)", (chat, what))

    def record(self, chat: str, failed=None) -> None:
        """Start recording a voice message for the chat."""
        self.call("Record", "(s)", (chat,), failed=failed)

    def stop_recording(self, send: bool, then=None, failed=None) -> None:
        """End the recording, and send it or drop it."""
        self.call("StopRecording", "(b)", (send,), then, failed, timeout=UPLOAD_MS)

    def archived(self, then, limit: int = 50) -> None:
        self.call("ListArchived", "(u)", (limit,), then)

    def stream(self, chat: str, message: str, then, failed=None) -> None:
        """A video to play as it comes: then((file, whole, checked)) at once."""
        self.call("Stream", "(ss)", (chat, message), then, failed, all_out=True)

    def members(self, chat: str, then, failed=None) -> None:
        """A group's members but you, as [(id, name)]: whom a message can mention."""
        self.call("Members", "(s)", (chat,), lambda rows: then([tuple(row) for row in rows]), failed)

    def pin(self, chat: str, pinned: bool, failed=None) -> None:
        self.call("Pin", "(sb)", (chat, pinned), failed=failed)

    def mute_chat(self, chat: str, until: int, failed=None) -> None:
        """Silence a chat until `until` (s), for ever (-1), or no more (0)."""
        self.call("MuteChat", "(sx)", (chat, until), failed=failed)

    def archive(self, chat: str, archived: bool, failed=None) -> None:
        self.call("Archive", "(sb)", (chat, archived), failed=failed)

    def mark_unread(self, chat: str, failed=None) -> None:
        self.call("MarkUnread", "(s)", (chat,), failed=failed)

    def mark_read(self, chat: str) -> None:
        self.call("MarkRead", "(s)", (chat,))

    def viewing(self, chat: str) -> None:
        """The chat on screen ("" for none): the daemon doesn't notify for it."""
        self.call("Viewing", "(s)", (chat,))

    def media(self, chat: str, message: str, then, failed=None) -> None:
        self.call("Media", "(ss)", (chat, message), then, failed, timeout=UPLOAD_MS)

    def more_history(self, chat: str) -> None:
        """Ask for messages older than the daemon holds; they come as its History signal."""
        self.call("MoreHistory", "(s)", (chat,))

    def logout(self, then=None, failed=None) -> None:
        self.call("Logout", None, (), then, failed)


class Services:
    """Every inbox daemon running. watch(fn): fn(service, what, args) for "added",
    "removed", "props", and each of the daemon's signals by name ("Message",
    "ChatChanged", "Open", "Activity", "Presence")."""

    _shared = None

    @classmethod
    def shared(cls) -> "Services":
        if cls._shared is None:
            cls._shared = cls()
        return cls._shared

    def __init__(self):
        self.by_name: dict[str, Service] = {}  # bus name -> Service
        self.watchers = []
        self.conn = None
        try:
            self.conn = Gio.bus_get_sync(Gio.BusType.SESSION, None)
        except GLib.Error as e:
            log(f"no session bus: {e.message}")
            return
        self.conn.signal_subscribe(DBUS, DBUS, "NameOwnerChanged", "/org/freedesktop/DBus", PREFIX.rstrip("."),
                                   Gio.DBusSignalFlags.MATCH_ARG0_NAMESPACE, self.on_owner)
        self.conn.call(DBUS, "/org/freedesktop/DBus", DBUS, "ListNames", None, None,
                       Gio.DBusCallFlags.NONE, CALL_MS, None, self.on_names)

    def watch(self, fn) -> None:
        self.watchers.append(fn)

    def unwatch(self, fn) -> None:
        if fn in self.watchers:
            self.watchers.remove(fn)

    @property
    def list(self) -> list[Service]:
        return sorted(self.by_name.values(), key=lambda s: s.name)

    def get(self, name: str) -> Service | None:
        """By its short name ("WhatsApp"), any case."""
        return next((s for s in self.by_name.values() if s.name.lower() == name.lower()), None)

    @property
    def unread(self) -> int:
        return sum(s.unread for s in self.by_name.values())

    def tell(self, service: Service, what: str, args) -> None:
        for fn in list(self.watchers):
            try:
                fn(service, what, args)
            except Exception as e:  # one listener's bug mustn't stop the others
                log(f"{what}: {e!r}")

    def on_names(self, conn, result) -> None:
        try:
            names = conn.call_finish(result).unpack()[0]
        except GLib.Error as e:
            log(e.message)
            return
        for name in names:
            if name.startswith(PREFIX):
                self.add(name)

    def on_owner(self, _conn, _sender, _path, _iface, _signal, params) -> None:
        name, _old, new = params.unpack()
        if new:
            self.add(name)
        else:
            service = self.by_name.pop(name, None)
            if service:
                service.close()
                self.tell(service, "removed", None)

    def add(self, name: str) -> None:
        old = self.by_name.pop(name, None)
        if old:
            old.close()
        service = self.by_name[name] = Service(self.conn, name, self.tell)
        self.tell(service, "added", None)
