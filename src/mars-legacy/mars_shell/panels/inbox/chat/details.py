"""Details: a chat's card, over the conversation's right side. A person: their picture, name,
number and "about", and Block. A group: its picture, name, description, who made it and
when, its members (admins first; an admin can make others admins, or remove them), its
invite link (copied), and Leave. Both: disappearing messages, chosen from WhatsApp's
three lengths. A choice that can't be undone (block, leave, remove) asks first, in a menu
under it (shared/menu.py)."""

import time

from gi.repository import Gdk, GLib, Gtk, Pango

from mars_shell.shared import menu
from mars_shell.shared.avatar import Avatar
from mars_shell.shared.rows import Group, Row, box, label

from ..look import FACE, GLYPH_CLOSE

GLYPH_TIMER = "\U000F13AB"   # a clock with an arrow: disappearing messages
GLYPH_LINK = "\U000F0337"
GLYPH_BLOCK = "\U000F00B2"   # (struck through)
GLYPH_LEAVE = "\U000F0206"   # an arrow out of a door
COPIED_MS = 3000             # how long "Copied" says so

# disappearing messages, as WhatsApp offers them
LENGTHS = ((0, "Off"), (86400, "24 hours"), (7 * 86400, "7 days"), (90 * 86400, "90 days"))
ROLES = {"owner": "Owner", "admin": "Admin"}


def length_name(seconds: int) -> str:
    for s, name in LENGTHS:
        if s == seconds:
            return name
    if seconds % 86400 == 0:
        return f"{seconds // 86400} days"
    return f"{seconds // 3600} hours"


class Details(Gtk.Box):
    """on_close() when its close button is clicked; on_chat(chat) opens a member's chat."""

    def __init__(self, on_close, on_chat, on_say):
        super().__init__(orientation=Gtk.Orientation.VERTICAL, css_classes=["details"])
        self.on_close, self.on_chat, self.on_say = on_close, on_chat, on_say
        self.service = self.chat = self.info = None
        self.asking = 0          # which request is the latest (an older answer is dropped)
        top = box(False, "top")
        top.append(label("Details", "title", xalign=0, hexpand=True))
        close = Gtk.Button(label=GLYPH_CLOSE, css_classes=["icon"], tooltip_text="Close (Escape)", focusable=False)
        close.connect("clicked", lambda _b: self.on_close())
        top.append(close)
        self.append(top)
        self.body = box(True, "body")
        scroller = Gtk.ScrolledWindow(child=self.body, hscrollbar_policy=Gtk.PolicyType.NEVER, vexpand=True,
                                      propagate_natural_height=True)
        self.append(scroller)

    # ── what it shows ──

    def show_chat(self, service, chat: dict) -> None:
        """Shows what's known of `chat` at once (its name, its small picture), then the rest
        once the daemon has it."""
        self.service, self.chat, self.info = service, chat, None
        self.asking += 1
        asking = self.asking
        self.fill(dict(id=chat["id"], name=chat.get("name", ""), group=bool(chat.get("group")),
                       picture=chat.get("picture", ""), expiration=chat.get("expiration", 0)), loading=True)

        def got(info) -> None:
            if asking == self.asking:
                self.info = info
                self.fill(info)

        def failed(why: str) -> None:
            if asking == self.asking:
                self.fill(dict(id=chat["id"], name=chat.get("name", ""), group=bool(chat.get("group")),
                               picture=chat.get("picture", ""), expiration=chat.get("expiration", 0)),
                          failed=why)
        service.chat_info(chat["id"], got, failed)

    def refresh(self) -> None:
        if self.service is not None and self.chat is not None:
            self.show_chat(self.service, self.chat)

    def clear(self) -> None:
        while child := self.body.get_first_child():
            self.body.remove(child)

    def fill(self, info: dict, loading: bool = False, failed: str = "") -> None:
        self.clear()
        group = info.get("group")
        hero = box(True, "hero", halign=Gtk.Align.CENTER)
        avatar = Avatar(96, halign=Gtk.Align.CENTER)
        avatar.set(info.get("name", ""), info.get("picture", "") or (self.chat or {}).get("picture", ""))
        hero.append(avatar)
        hero.append(label(info.get("name", ""), "name", xalign=0.5, wrap=True, justify=Gtk.Justification.CENTER,
                          max_width_chars=26))
        said = []
        if group and info.get("members"):
            n = len(info["members"])
            said.append(f"Group · {n} member{'s' if n != 1 else ''}")
        elif group:
            said.append("Group")
        elif info.get("number") and info["number"] != info.get("name"):
            said.append(info["number"])
        if info.get("business"):
            said.append("Business")
        if said:
            hero.append(label(" · ".join(said), "sub", "num", xalign=0.5, selectable=True))
        self.body.append(hero)
        if loading:
            self.body.append(label("Asking WhatsApp…", "sub", "quiet", xalign=0.5))
        if failed:
            self.body.append(label(f"Couldn't get the details: {failed}", "sub", "quiet", xalign=0.5, wrap=True))
        about = (info.get("about") or "").strip()
        if about:
            heading = "Description" if group else "About"
            self.body.append(label(heading, "header", xalign=0))
            words = Group(self.body)
            words.add(label(about, "about", xalign=0, wrap=True, wrap_mode=Pango.WrapMode.WORD_CHAR, selectable=True,
                            max_width_chars=34))
        if info.get("created"):
            when = time.strftime("%-d %b %Y", time.localtime(info["created"]))
            by = f" by {info['creator']}" if info.get("creator") else ""  # ("you", or their name)
            self.body.append(label(f"Made{by} on {when}", "sub", "quiet", xalign=0, wrap=True))

        settings = Group(self.body)
        timer = Row("Disappearing messages", lead=GLYPH_TIMER, value=length_name(info.get("expiration", 0)),
                    on_click=lambda: self.choose_length(timer))
        settings.add(timer.widget)
        if group and not loading and (info.get("admin") or not info.get("locked")):
            link = Row("Invite link", lead=GLYPH_LINK, sub="Copy it, to share",
                       on_click=lambda: self.copy_link(link))
            settings.add(link.widget, indent=True)

        if group and info.get("members"):
            self.body.append(label("Members", "header", xalign=0))
            members = Group(self.body)
            for member_id, name, role, picture in info["members"]:
                members.add(self.member_row(member_id, name, role, picture, bool(info.get("admin"))).widget,
                            indent=True)

        if not loading:
            ends = Group(self.body)
            if group:
                leave = Row("Leave the group…", lead=GLYPH_LEAVE, title_cls=("danger",),
                            on_click=lambda: self.ask(leave, "Leave this group?", "Leave", self.leave))
                ends.add(leave.widget)
            else:
                blocked = bool(info.get("blocked"))
                who = (self.chat or {}).get("name") or "them"
                block = Row("Unblock" if blocked else "Block…", lead=GLYPH_BLOCK,
                            title_cls=() if blocked else ("danger",),
                            on_click=lambda: self.block(False) if blocked else
                            self.ask(block, f"Block {who}?", "Block", lambda: self.block(True)))
                ends.add(block.widget)

    def member_row(self, member_id: str, name: str, role: str, picture: str, admin: bool) -> Row:
        you = role.startswith("you")
        role = role.split()[-1]
        avatar = Avatar(FACE)
        avatar.set(name, picture)

        def choices() -> list:
            return self.member_choices(member_id, name, role, admin)
        row = Row(name, value=ROLES.get(role), size="tall",
                  on_click=None if you else lambda: menu.under(row.widget, choices, held=row.widget))
        if not you:  # (a right click, or a long press, as anywhere: the same menu, at the pointer)
            menu.attach(row.widget, choices, held=row.widget)
        row.widget.prepend(avatar)
        avatar.add_css_class("lead")
        return row

    # ── what can be done here ──

    def member_choices(self, member_id: str, name: str, role: str, admin: bool) -> list:
        """A member's menu: their chat, and for an admin, the changes an admin can make."""
        choices = [(f"Message {name}", lambda: self.on_chat(member_id, name))]
        if admin:
            choices.append(None)
            if role == "member":
                choices.append(("Make an admin", lambda: self.change(member_id, "admin")))
            elif role == "admin":
                choices.append(("Dismiss as admin", lambda: self.change(member_id, "member")))
            choices.append((f"Remove {name}…", (f"Remove {name} from the group?",
                                                 [("Remove", lambda: self.change(member_id, "remove"), "danger")]),
                            "danger"))
        return choices

    def change(self, member_id: str, what: str) -> None:
        self.service.change_member(self.chat["id"], member_id, what, then=lambda _r: self.refresh(),
                                   failed=lambda why: self.on_say(f"Couldn't: {why}"))

    def choose_length(self, row: Row) -> None:
        current = (self.info or self.chat or {}).get("expiration", 0)

        def pick(seconds: int) -> None:
            row.value.set_label(length_name(seconds))
            self.service.set_expiration(self.chat["id"], seconds,
                                        then=lambda _r: self.refresh(),
                                        failed=lambda why: (row.value.set_label(length_name(current)),
                                                            self.on_say(f"Couldn't: {why}")))
        menu.under(row.widget, lambda: [(name, lambda s=s: pick(s), *(["current"] if s == current else []))
                                        for s, name in LENGTHS], held=row.widget)

    def copy_link(self, row: Row) -> None:
        row.sub.set_label("Asking for it…")

        def got(link: str) -> None:
            Gdk.Display.get_default().get_clipboard().set(link)
            row.sub.set_label("Copied")
            GLib.timeout_add(COPIED_MS, lambda: row.sub.set_label("Copy it, to share") and False)

        def failed(why: str) -> None:
            row.sub.set_label(f"Couldn't: {why}")
        self.service.invite_link(self.chat["id"], False, got, failed)

    def ask(self, row: Row, question: str, do: str, then) -> None:
        """Something that can't be undone, asked first: `do` under the question, in a menu
        under the row."""
        menu.under(row.widget, lambda: [(do, then, "danger")], heading=question, held=row.widget)

    def block(self, blocked: bool) -> None:
        self.service.block(self.chat["id"], blocked, then=lambda _r: self.refresh(),
                           failed=lambda why: self.on_say(f"Couldn't: {why}"))

    def leave(self) -> None:
        self.service.leave(self.chat["id"], then=lambda _r: self.refresh(),
                           failed=lambda why: self.on_say(f"Couldn't: {why}"))
