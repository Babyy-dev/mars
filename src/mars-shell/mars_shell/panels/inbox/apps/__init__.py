"""The apps the inbox knows, each described once: how it shows (the badge on a chat's
picture, the tag in a conversation's header, its line in the switcher) and what it has
that others don't. Shared code asks here (app_of(service.name).calls) rather than checking
an app by name; what only one app draws lives in its own folder (apps/whatsapp, ...).

An account is one daemon (org.mars.Inbox.<Name> on the bus); two of the same app are two
accounts, each its own line in the switcher, told apart by the account's name."""

from dataclasses import dataclass


@dataclass(frozen=True)
class App:
    name: str              # as its daemon is called on the bus, org.mars.Inbox.<name>
    glyph: str             # Nerd Font: the badge, the tag, the switcher's line
    color: str             # a theme role (colors.css) for the glyph
    status: bool = False   # Status posts (apps/whatsapp/status.py)
    calls: bool = False    # voice and video calls placed from here
    # how a chat that's "for you" is told: one-to-one chats always; groups when they name you
    # (every app) or, where groups are small and personal, whenever they're unread
    groups_for_you: bool = False

    @property
    def css(self) -> str:
        return f"app-{self.name.lower()}"


APPS = {app.name.lower(): app for app in (
    App("WhatsApp", "\U000F05A3", "green", status=True, calls=True, groups_for_you=True),
    App("Telegram", "\uF2C6", "accent_alt"),
    App("Gmail", "\U000F02AB", "orange"),
)}
UNKNOWN_GLYPH = "\U000F0361"  # a speech bubble: a service this shell has no description of
GLYPH_FOR_YOU = "\U000F02D1"  # a heart
GLYPH_ALL = "\U000F0361"


def app_of(service_name: str) -> App:
    return APPS.get(service_name.lower()) or App(service_name, UNKNOWN_GLYPH, "fg")


def attach(thread, service, chat: dict) -> None:
    """Fits an open conversation to its chat and app (after Thread.open): a chat you can't
    write in gets its footer in the composer's place; an app's own parts (a forum's topics)
    come from its folder, apps/<app>/attach(), where it has one."""
    if chat.get("readonly"):
        from ..footer import ReadOnlyFooter
        thread.set_footer(ReadOnlyFooter(service, chat))
    own = _own(service)
    if own is not None and hasattr(own, "attach"):
        own.attach(thread, service, chat)


def list_bar(service, on_pick):
    """What an app puts over the chat list in its account's view (Telegram's folders), or
    None: a PillRow-like widget with .chosen, .refresh() and .chats(then, limit) -> bool
    (False: the usual list). on_pick(key): one of its choices was taken."""
    own = _own(service)
    return own.list_bar(service, on_pick) if own is not None and hasattr(own, "list_bar") else None


def _own(service):
    """The app's own folder (apps/<app>), where it has one."""
    import importlib

    try:
        return importlib.import_module(f"{__name__}.{app_of(service.name).name.lower()}")
    except ModuleNotFoundError:
        return None


def for_you(chat: dict) -> bool:
    """Something here waits for you: a person wrote and it's unread, or a group named you.
    Muted, archived and read chats never are; nor is a group only chatting along."""
    if chat.get("archived") or not (chat.get("unread") or chat.get("marked")):
        return False
    if chat.get("mentioned"):
        return True
    if chat.get("muted") or chat.get("stranger"):  # (stranger: not among your contacts, or a bot)
        return False
    return not chat.get("group") or app_of(chat.get("service", "")).groups_for_you


# the badge (bottom right of a chat's picture) and the header's tag, coloured per app
CSS = "".join(f".{app.css} .app-glyph {{ color: @{app.color}; }}\n" for app in APPS.values()) + """
/* (the row's gap after the picture goes after the badge, so the badge sits on its corner) */
.chat .app-badged > avatar { margin-right: 0; }
.chat .app-badged { margin-right: 12px; }
.app-badge { background-color: @bg; border-radius: 999px; min-width: 18px; min-height: 18px; }
.app-badge .app-glyph { font-size: 11px; }
.topic-bar { margin: 8px 0 2px; }
.folder-bar { margin: 0 14px 6px; }
.readonly-footer { padding: 12px 0 4px; }
.app-tag { border-radius: 999px; padding: 0 8px; min-height: 20px; background-color: alpha(@fg, 0.07); }
.app-tag .app-glyph { font-size: 11px; margin-right: 5px; }
.app-tag .app-name { font-size: 11px; font-weight: 600; color: alpha(@fg, 0.75); }
"""
