"""The polkit authentication agent: polkitd asks it to authenticate the user when a
program needs privileges (pkexec, a service's polkit action). No GTK: the panel shows the
prompt, this talks to polkitd and to PAM.

It implements polkit's agent D-Bus interface (BeginAuthentication, CancelAuthentication)
itself, rather than subclassing PolkitAgent.Listener: returning an error from that
Listener's async vfunc crashes PyGObject, and the error is how polkitd learns the prompt
was dismissed (pkexec then exits 126, not 127). The PAM conversation itself goes
through PolkitAgent.Session (polkit-agent-helper-1), as every agent does.

Careful when testing: on this machine pam_faillock counts a cancelled conversation as a
failed login, and three lock the account (screen lock included) for 10 minutes."""

import os
import sys

import gi

gi.require_version("Polkit", "1.0")
gi.require_version("PolkitAgent", "1.0")
from gi.repository import Gio, GLib, Polkit, PolkitAgent  # noqa: E402

PATH = "/dev/marsian/Shell/PolkitAgent"
XML = """
<node><interface name="org.freedesktop.PolicyKit1.AuthenticationAgent">
  <method name="BeginAuthentication">
    <arg direction="in" type="s"/><arg direction="in" type="s"/><arg direction="in" type="s"/>
    <arg direction="in" type="a{ss}"/><arg direction="in" type="s"/><arg direction="in" type="a(sa{sv})"/>
  </method>
  <method name="CancelAuthentication"><arg direction="in" type="s"/></method>
</interface></node>
"""
CANCELLED = "org.freedesktop.PolicyKit1.Error.Cancelled"
RETRY_REGISTER_S = 30  # another agent (polkit-kde from an old login) may still hold the session


def log(msg: str) -> None:
    print(f"mars-shell: polkit: {msg}", file=sys.stderr, flush=True)


def identity_of(kind: str, details: dict):
    if kind == "unix-user" and "uid" in details:
        return Polkit.UnixUser.new(details["uid"])
    if kind == "unix-group" and "gid" in details:
        return Polkit.UnixGroup.new(details["gid"])
    return None


def user_name(identity) -> str:
    try:
        return identity.get_name() or ""
    except (AttributeError, GLib.Error):
        return ""


class Request:
    """One authentication polkitd asked for. The UI (the panel) gets told what PAM says
    through its callbacks, and answers with respond() / cancel()."""

    def __init__(self, invocation, action_id, message, icon, details, cookie, identities):
        self.invocation = invocation
        self.action_id, self.message, self.icon = action_id, message, icon
        self.details, self.cookie = details, cookie
        idents = [i for i in (identity_of(k, d) for k, d in identities) if i is not None]
        mine = [i for i in idents if isinstance(i, Polkit.UnixUser) and i.get_uid() == os.getuid()]
        self.identity = (mine or idents or [None])[0]
        self.user = user_name(self.identity)
        self.session = None
        self.answered = False   # a password went in for the current session
        self.done = False
        self.ui = None          # the panel: on_prompt(text, echo), on_info(text),
                                # on_error(text), on_failed(), on_finished(request)

    @property
    def program(self) -> str:
        """What's asking: pkexec's command line, else the action."""
        return self.details.get("command_line") or self.details.get("program") or self.action_id

    def start(self):
        """A PAM conversation (again, after a wrong password)."""
        if self.done or self.identity is None:
            if self.identity is None:
                self.finish(False)
            return
        self.answered = False
        session = self.session = PolkitAgent.Session.new(self.identity, self.cookie)
        session.connect("request", lambda _s, text, echo: self.ui and self.ui.on_prompt(text, echo))
        session.connect("show-info", lambda _s, text: self.ui and self.ui.on_info(text))
        session.connect("show-error", lambda _s, text: self.ui and self.ui.on_error(text))
        session.connect("completed", self.on_completed)
        session.initiate()

    def respond(self, text: str):
        if self.session and not self.done:
            self.answered = True
            self.session.response(text)

    def on_completed(self, session, gained: bool):
        if session is not self.session or self.done:
            return
        self.session = None
        if gained:
            self.finish(True)
        elif self.answered:  # a wrong password: say so, and ask again
            if self.ui:
                self.ui.on_failed()
            GLib.idle_add(lambda: (self.start(), False)[1])
        else:  # PAM ended without an answer (cancelled, or the account is locked)
            self.finish(False)

    def cancel(self):
        """The user dismissed it (or polkitd cancelled it)."""
        if self.done:
            return
        session, self.session = self.session, None
        if session:
            session.cancel()
        self.finish(False)

    def finish(self, gained: bool):
        if self.done:
            return
        self.done = True
        if gained:
            self.invocation.return_value(None)
        else:
            self.invocation.return_dbus_error(CANCELLED, "The authentication was dismissed")
        if self.ui:
            self.ui.on_finished(self)


class Agent:
    """Registers with polkitd for this login session; on_begin(request) and
    on_cancel(cookie) are the panel's."""

    def __init__(self, on_begin, on_cancel):
        self.on_begin, self.on_cancel = on_begin, on_cancel
        self.conn = None
        self.registered = False

    def start(self) -> None:
        try:
            self.conn = Gio.bus_get_sync(Gio.BusType.SYSTEM, None)
            info = Gio.DBusNodeInfo.new_for_xml(XML).interfaces[0]
            self.conn.register_object(PATH, info, self.on_call, None, None)
        except GLib.Error as e:
            log(f"no system bus: {e.message}")
            return
        self.register()

    def register(self) -> bool:
        try:
            subject = Polkit.UnixSession.new_for_process_sync(os.getpid(), None)
            locale = os.environ.get("LC_MESSAGES") or os.environ.get("LANG") or "C"
            Polkit.Authority.get_sync(None).register_authentication_agent_sync(subject, locale, PATH, None)
        except GLib.Error as e:
            if not getattr(self, "said", False):
                log(f"not the agent yet ({e.message}); trying every {RETRY_REGISTER_S}s")
                self.said = True
            GLib.timeout_add_seconds(RETRY_REGISTER_S, self.register)
            return GLib.SOURCE_REMOVE
        self.registered = True
        log("registered")
        return GLib.SOURCE_REMOVE

    def on_call(self, _conn, sender, _path, _iface, method, params, invocation):
        try:
            if method == "BeginAuthentication":
                action_id, message, icon, details, cookie, identities = params.unpack()
                self.on_begin(Request(invocation, action_id, message, icon, details, cookie, identities))
            elif method == "CancelAuthentication":
                invocation.return_value(None)
                self.on_cancel(params.unpack()[0])
            else:
                invocation.return_dbus_error("org.freedesktop.DBus.Error.UnknownMethod", method)
        except Exception as e:
            log(f"{method}: {e!r}")
            invocation.return_dbus_error(CANCELLED, str(e))
