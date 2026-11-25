"""Composer: the field a conversation is answered in, and what rides along with a send:

    (A) Alice                                               a group's members, as "@" is typed
    Replying to Alice: "That ridge looks steep"      [x]    the message it answers
    [picture] IMG_2041.jpg · 2.1 MB                 [x]    a photo or a file
    Editing your message: "See you at six"          [x]    whose text is in the field to change
    ● Recording 0:07                                [x]    a voice message being spoken
    [clip] [ Message                              ] [send, or a microphone while it's empty]

Enter sends, Shift+Enter makes a line; the field grows to a few lines, then scrolls. A file
gets here by the clip button (a file chooser), by pasting a copied file or picture, or by
being dropped on the conversation; the text is then its caption. Escape steps out of a
reply, an edit, a recording or a held file before it does anything else (step_back()).

"@" and a few letters offer whom the chat can name: a group's members and "Everyone"
(@all), or the person of the chat (on_members(then) fetches them; also while editing);
picked, "@Alice" goes into the field, and out as WhatsApp writes a mention: "@" and the first
part of their id, which the daemon tags as one. Up and Down choose, Tab or Enter picks.

Typing is told as it happens (on_typing("typing"), then "" once it stops), for the other
side's "typing…".

It holds no service: on_send(text, path, reply_to, with_preview), on_edit(message_id, text),
on_act("share-contact" | "share-place", ...), on_typing(what) and on_record("start" | "send" |
"cancel") are the conversation's (thread.py). What can be done with a message already sent
(its menu) is the conversation's too."""

import os
import re
import time

from gi.repository import Gdk, GdkPixbuf, GLib, Gtk, Pango

from mars_shell.shared import menu
from mars_shell.shared.avatar import Avatar
from mars_shell.shared.rows import box, label

from .photo import Photo, preview
from .placeform import PlaceForm
from .pollform import PollForm
from ..look import GLYPH_ATTACH, GLYPH_CLOSE, GLYPH_MIC, GLYPH_REACT, GLYPH_SEND, KIND_GLYPHS

FIELD_LINES = 5      # the field grows to this many lines, then scrolls
THUMB = 40           # px, a file waiting to be sent
PICTURES = (".jpg", ".jpeg", ".png", ".webp", ".gif")
TYPING_EVERY_S = 8   # "typing" is said again this often while it goes on
TYPING_IDLE_S = 5    # and taken back after this long without a key
MENTION_ROWS = 5.5   # members seen at once (the list scrolls to the rest)
MENTION_ROW = 36     # px, one member's row
MENTION_AVATAR = 24
TYPED_MENTION = re.compile(r"(?:^|\s)@([^\s@]*)$")  # "@" and what follows it, up to the cursor
# ":" and a word being typed (two letters at least: ":)" and "10:30" aren't asking)
TYPED_EMOJI = re.compile(r"(?:^|\s):([a-z0-9_+\-]{2,})$", re.I)
EMOJI_OFFERED = 30   # emoji offered for a typed ":word" at most
PREVIEW_WAIT_MS = 500  # a link's preview is asked for once typing pauses this long
LINK = re.compile(r"(?<![\w@])(?:https?://|www\.)\S+", re.IGNORECASE)


def first_url(text: str) -> str | None:
    """The first web address in a text, as written there (as the daemon finds it)."""
    found = LINK.search(text)
    if not found:
        return None
    url = found.group(0).rstrip(".,!?:;)]}'\">")
    return url if len(url) > 8 and "." in url else None
PASTED = os.path.join(GLib.get_user_cache_dir(), "mars/inbox/pasted")  # pictures pasted from the clipboard


def size_text(size: int) -> str:
    return f"{size / 1e6:.1f} MB" if size >= 1e5 else f"{max(1, round(size / 1e3))} kB"


_emoji_list = None  # the emoji panel's list, read the first time a ":word" is typed


def emoji_matching(word: str) -> list[tuple[str, str]]:
    """(emoji, name) for those named like `word`, best first: the emoji panel's ranking, then
    how often and lately you've used each (in your skin tone where you chose one)."""
    global _emoji_list
    from mars_shell.panels.emoji.data import frecency, load_emoji, score, shared_state, words
    if _emoji_list is None:
        try:
            _emoji_list = load_emoji()
        except (OSError, ValueError):
            _emoji_list = []
    terms = words(word.replace("_", " "))
    if not terms:
        return []
    state, now = shared_state(), time.time()
    ranked = []
    for e in _emoji_list:
        points = score(e, terms)
        if points is not None:
            # (equally good: the shorter name, "fire" before "firefighter")
            ranked.append((points - min(4.0, frecency(state["uses"].get(e.base, []), now)), len(e.name), e.order, e))
    ranked.sort(key=lambda r: r[:3])
    return [(e.glyph(state["tones"].get(e.base, 0)), e.name) for *_rank, e in ranked[:EMOJI_OFFERED]]


def used_emoji(glyph: str) -> None:
    """Counted as used, as the emoji panel counts a pick (its most used come first)."""
    from mars_shell.panels.emoji.data import count_use, save_state, shared_state
    state = shared_state()
    count_use(state, next((e.base for e in _emoji_list or () if glyph in (e.base, *e.tones)), glyph))
    save_state(state)


class Composer(Gtk.Box):
    """attach_button=False: no button for the file chooser (a layer that holds the keyboard
    would keep it from the chooser's window); pasting and dropping still attach."""

    def __init__(self, on_send, attach_button: bool = True, on_edit=None, on_act=None, on_typing=None,
                 on_record=None, on_members=None, on_poll=None, on_preview=None, pick_emoji=None):
        super().__init__(orientation=Gtk.Orientation.VERTICAL)
        self.on_send = on_send
        self.on_edit, self.on_act, self.on_typing, self.on_record = on_edit, on_act, on_typing, on_record
        self.on_members, self.on_poll, self.on_preview = on_members, on_poll, on_preview
        self.drafting = False     # a draft is being put back (put_draft): not typing
        self.preview_url = None   # the link whose preview shows above the field
        self.preview_off = set()  # links sent without their preview (its × was clicked)
        self.preview_timer = 0
        self.members = None     # the group's [(id, name)], once asked for (None: not yet)
        self.picked = {}        # names put in as mentions -> the digits they go out as
        self.mention_at = None  # where the "@" being typed is (an offset), while members are offered
        self.mention_shut = None  # the "@" whose offer Escape put away
        self.editing = None     # one of your messages, its text in the field to change
        self.recording = 0      # when the voice message being spoken began (0: none)
        self.record_timer = 0
        self.typing_told = 0.0  # when "typing" was last said (0: not said, or taken back)
        self.typing_timer = 0
        self.attachment = None  # a file to send with (or instead of) the text
        self.replying = None    # the message the next send answers
        self.attached = box(False, "attached", visible=False)
        self.reply_strip = box(False, "attached", visible=False)
        self.edit_strip = box(False, "attached", visible=False)
        self.record_strip = box(False, "attached", "recording", visible=False)
        self.preview_strip = box(False, "attached", "previewing", visible=False)
        self.mention_list = Gtk.ListBox(css_classes=["rows", "mentioning"], visible=False,
                                        selection_mode=Gtk.SelectionMode.SINGLE, activate_on_single_click=True,
                                        can_focus=False)
        self.mention_list.connect("row-activated", lambda _l, row: self.choose_row(row))
        self.mention_scroller = Gtk.ScrolledWindow(child=self.mention_list, hscrollbar_policy=Gtk.PolicyType.NEVER,
                                                   propagate_natural_height=True, visible=False,
                                                   max_content_height=round(MENTION_ROW * MENTION_ROWS))
        self.append(self.mention_scroller)
        for strip in (self.reply_strip, self.preview_strip, self.attached, self.edit_strip, self.record_strip):
            self.append(strip)
        self.poll_form = PollForm(self.send_poll, self.close_poll)
        self.append(self.poll_form)
        self.place_form = PlaceForm(self.send_place, self.close_place)
        self.append(self.place_form)

        self.buffer = Gtk.TextBuffer()
        self.field = Gtk.TextView(buffer=self.buffer, wrap_mode=Gtk.WrapMode.WORD_CHAR, accepts_tab=False,
                                  css_classes=["multiline"], hexpand=True)
        keys = Gtk.EventControllerKey()
        keys.connect("key-pressed", self.on_key)
        self.field.add_controller(keys)
        self.field.connect("paste-clipboard", self.on_paste)
        line = self.field.create_pango_context().get_metrics(None).get_height() / Pango.SCALE
        # EXTERNAL: it scrolls past its last line, but shows no bar (whose least length would
        # otherwise be the field's least height)
        holder = Gtk.ScrolledWindow(child=self.field, hscrollbar_policy=Gtk.PolicyType.NEVER,
                                    vscrollbar_policy=Gtk.PolicyType.EXTERNAL, propagate_natural_height=True,
                                    min_content_height=round(line), max_content_height=round(line * FIELD_LINES),
                                    css_classes=["field", "multiline"], hexpand=True)
        self.hint = label("Message", "placeholder", xalign=0, valign=Gtk.Align.CENTER, can_target=False)
        over = Gtk.Overlay(child=holder, hexpand=True)
        over.add_overlay(self.hint)
        self.buffer.connect("changed", self.on_typed)
        self.said = None  # something to say in the empty field instead of "Message" (say())
        self.send_button = Gtk.Button(label=GLYPH_SEND, css_classes=["icon"], valign=Gtk.Align.END,
                                      tooltip_text="Send (Enter)", sensitive=False)
        self.send_button.connect("clicked", lambda _b: self.send())
        attach = Gtk.Button(label=GLYPH_ATTACH, css_classes=["icon", "attach"], valign=Gtk.Align.END,
                            tooltip_text="Send a photo or a file (or paste one, or drop it here), a poll, a contact or a place"
                            if on_poll else "Send a photo or a file (or paste one, or drop it here)",
                            visible=attach_button)
        attach.connect("clicked", lambda b: menu.under(b, lambda: [("Photo or file…", self.choose_file),
                                                                     ("Poll…", self.ask_poll),
                                                                     ("Contact…", self.share_contact),
                                                                     ("Place…", self.ask_place)])
                       if self.on_poll else self.choose_file())
        # emoji, from the emoji panel (pick_emoji(then, text): see Thread), put in where the cursor is
        self.pick_emoji = pick_emoji
        self.emoji_button = Gtk.Button(label=GLYPH_REACT, css_classes=["icon"], valign=Gtk.Align.END,
                                       tooltip_text="Emoji (or type : and a word)", visible=pick_emoji is not None)
        self.emoji_button.connect("clicked", lambda _b: self.ask_emoji())
        self.mic_button = Gtk.Button(label=GLYPH_MIC, css_classes=["icon"], valign=Gtk.Align.END,
                                     tooltip_text="Record a voice message", visible=on_record is not None)
        self.mic_button.connect("clicked", lambda _b: self.record())
        row = self.row = box(False, "composer")
        row.append(attach)
        row.append(over)
        row.append(self.emoji_button)
        row.append(self.mic_button)
        row.append(self.send_button)
        self.append(row)
        self.on_typed()

    # ── the field ──

    def text(self) -> str:
        start, end = self.buffer.get_bounds()
        return self.buffer.get_text(start, end, False)

    def focus(self) -> None:
        self.field.grab_focus()

    def ask_emoji(self) -> None:
        """The emoji panel, for one to put in the message where the cursor is."""
        if self.pick_emoji is None:
            return
        self.focus()

        def picked(emoji: str) -> None:
            self.buffer.insert_at_cursor(emoji)
            self.focus()
        self.pick_emoji(picked, text=True)

    def on_typed(self, _buffer=None) -> None:
        if self.text():
            self.said = None
        self.hint.set_visible(not self.text())
        self.hint.set_label(self.said or ("Add a caption" if self.attachment else "Message"))
        ready = bool(self.text().strip()) or self.attachment is not None or bool(self.recording)
        self.send_button.set_sensitive(ready)
        # a microphone while there is nothing to send, the send button once there is
        mic = self.on_record is not None and not ready and self.editing is None
        self.mic_button.set_visible(mic)
        self.send_button.set_visible(not mic)
        self.tell_typing(bool(self.text().strip()) and self.editing is None)
        self.offer_members()
        if self.preview_timer:
            GLib.source_remove(self.preview_timer)
        self.preview_timer = GLib.timeout_add(PREVIEW_WAIT_MS, self.check_preview)

    def put_draft(self, text: str) -> None:
        """What was being written here before, back in the field: nobody is told it's typed."""
        self.drafting = True
        self.buffer.set_text(text)
        self.drafting = False

    def tell_typing(self, typing: bool) -> None:
        """Say "typing" as it starts and every so often while it goes on; take it back once
        nothing has been typed for a while, or there is nothing left."""
        if self.on_typing is None or self.drafting:
            return
        if self.typing_timer:
            GLib.source_remove(self.typing_timer)
            self.typing_timer = 0
        if not typing:
            if self.typing_told:
                self.typing_told = 0.0
                self.on_typing("")
            return
        if time.monotonic() - self.typing_told > TYPING_EVERY_S:
            self.typing_told = time.monotonic()
            self.on_typing("typing")

        def idle() -> bool:
            self.typing_timer = 0
            self.tell_typing(False)
            return GLib.SOURCE_REMOVE
        self.typing_timer = GLib.timeout_add_seconds(TYPING_IDLE_S, idle)

    def say(self, text: str | None) -> None:
        """Something for the empty field to say ("Sending…", "Not sent: ..."), until typed over."""
        self.said = text
        self.field.set_tooltip_text(text)
        self.on_typed()

    def on_key(self, _ctrl, keyval, _code, state) -> bool:
        if self.mention_list.get_visible():
            if keyval in (Gdk.KEY_Up, Gdk.KEY_Down):
                self.move_choice(-1 if keyval == Gdk.KEY_Up else 1)
                return True
            if keyval in (Gdk.KEY_Tab, Gdk.KEY_Return, Gdk.KEY_KP_Enter):
                row = self.mention_list.get_selected_row()
                if row is not None:
                    self.choose_row(row)
                    return True
        if keyval in (Gdk.KEY_Return, Gdk.KEY_KP_Enter) and not state & Gdk.ModifierType.SHIFT_MASK:
            self.send()
            return True
        return False

    def send(self) -> None:
        if self.recording:
            return self.record_end("send")
        typed, path = self.text().strip(), self.attachment
        text = self.as_sent(typed)
        url = first_url(typed)
        with_preview = url is None or url not in self.preview_off
        if self.editing is not None:
            message, self.typing_told = self.editing, 0.0
            self.clear()
            if typed and typed != message.get("text", "").strip() and self.on_edit:
                self.on_edit(message["id"], text)
            return
        if not text and path is None:
            return
        self.typing_told = 0.0  # (the message itself ends the "typing…" over there)
        reply = self.replying["id"] if self.replying else ""
        self.clear()
        self.on_send(text, path, reply, with_preview)

    def clear(self) -> None:
        """Empty, with nothing riding along (after a send; as a conversation closes)."""
        self.buffer.set_text("")
        self.attach(None)
        self.reply_to(None)
        self.edit(None, keep_text=True)
        self.record_end("cancel")
        self.close_poll()
        self.close_place()
        self.show_preview(None)
        self.say(None)

    def restore(self, text: str, path: str | None) -> None:
        """Put back what a send that failed took, unless something new was typed since."""
        if not self.text() and self.attachment is None:
            self.buffer.set_text(self.as_read(text))
            self.attach(path)

    # ── a link's preview, while it's typed ──

    def check_preview(self) -> bool:
        """The first link in the field: its preview above it (asked of the daemon once)."""
        self.preview_timer = 0
        url = first_url(self.text())
        if url is None or url in self.preview_off or self.editing is not None or self.attachment is not None \
                or self.on_preview is None:
            self.show_preview(None)
        elif url != self.preview_url:
            self.preview_url = url

            def got(shown) -> None:
                if self.preview_url == url:
                    self.show_preview(shown if shown and shown.get("title") else None, keep_url=True)
            self.on_preview(url, got)
        return GLib.SOURCE_REMOVE

    def show_preview(self, shown: dict | None, keep_url: bool = False) -> None:
        if not keep_url:
            self.preview_url = None
        self.empty(self.preview_strip)
        self.preview_strip.set_visible(shown is not None)
        if shown is None:
            return
        if shown.get("thumb"):
            texture = preview(shown["thumb"])
            if texture is not None:
                self.preview_strip.append(Photo(texture, 44, 44))
        words = box(True, hexpand=True, valign=Gtk.Align.CENTER)
        words.append(label(shown["title"], "title", xalign=0, ellipsize=Pango.EllipsizeMode.END))
        said = shown.get("description") or shown.get("url", "")
        words.append(label(said, "sub", xalign=0, ellipsize=Pango.EllipsizeMode.END))
        self.preview_strip.append(words)
        url = shown.get("url") or self.preview_url

        def off(_=None) -> None:
            self.preview_off.add(url)
            self.show_preview(None)
        self.preview_strip.append(self.closer("Send it without the preview", off))

    # ── a poll ──

    def share_contact(self) -> None:
        """Someone to share here as a contact card (the thread asks whom)."""
        if self.on_act:
            self.on_act("share-contact", None)

    def ask_poll(self) -> None:
        """The poll form instead of the message field."""
        self.reply_to(None)
        self.edit(None)
        self.row.set_visible(False)
        self.poll_form.open()

    def close_poll(self) -> None:
        if not self.poll_form.get_visible() and self.row.get_visible():
            return
        self.poll_form.set_visible(False)
        self.row.set_visible(True)
        self.field.grab_focus()

    def ask_place(self) -> None:
        """The place search instead of the message field."""
        self.reply_to(None)
        self.edit(None)
        self.close_poll()
        self.row.set_visible(False)
        self.place_form.open()

    def close_place(self) -> None:
        if not self.place_form.get_visible() and self.row.get_visible():
            return
        self.place_form.close()
        self.row.set_visible(True)
        self.field.grab_focus()

    def send_place(self, latitude: float, longitude: float, name: str, address: str) -> None:
        self.close_place()
        if self.on_act is not None:
            self.on_act("share-place", {"latitude": latitude, "longitude": longitude, "name": name,
                                        "address": address})

    def send_poll(self, question: str, options: list[str], selectable: int) -> None:
        self.close_poll()
        if self.on_poll is not None:
            self.on_poll(question, options, selectable)

    def step_back(self) -> bool:
        """Escape: out of a reply, an edit, a recording or a held file first. False if there was none."""
        if self.poll_form.get_visible():
            self.close_poll()
            return True
        if self.place_form.get_visible():
            self.close_place()
            return True
        if self.mention_list.get_visible():
            self.mention_shut = self.mention_at
            self.offer_members()
            return True
        held = (self.replying is not None or self.attachment is not None or self.editing is not None
                or bool(self.recording))
        if not held:
            return False
        self.reply_to(None)
        self.edit(None)
        self.record_end("cancel")
        self.attach(None)
        return True

    # ── mentions ──

    def new_chat(self) -> None:
        """Another chat: its members are other people."""
        self.members, self.picked, self.mention_shut = None, {}, None
        self.offer_members()

    def as_sent(self, text: str) -> str:
        """The names put in as mentions, as WhatsApp writes them: "@" and their digits (the
        longest name first: "@Alice K" isn't "@Alice" and a " K")."""
        for name in sorted(self.picked, key=len, reverse=True):
            text = re.sub(rf"@{re.escape(name)}(?!\w)", f"@{self.picked[name]}", text)
        return text

    def as_read(self, text: str) -> str:
        """as_sent() undone: the digits back as the names they were put in as."""
        for name, digits in self.picked.items():
            text = re.sub(rf"@{digits}(?!\d)", lambda _m, name=name: f"@{name}", text)
        return text

    def named(self, text: str) -> list[str]:
        """The names put in as mentions that `text` (as read) has."""
        return [name for name in self.picked if f"@{name}" in text]

    def typed_mention(self) -> tuple[int, str] | None:
        """The "@" being typed, as (its offset, what follows it), if the cursor is in one."""
        cursor = self.buffer.get_iter_at_mark(self.buffer.get_insert())
        start = cursor.copy()
        start.set_line_offset(0)
        before = self.buffer.get_text(start, cursor, False)
        found = TYPED_MENTION.search(before)
        if found is None:
            return None
        return cursor.get_offset() - len(found.group(1)) - 1, found.group(1)

    def typed_emoji(self) -> tuple[int, str] | None:
        """The ":word" being typed, as (the colon's offset, the word), if the cursor ends one."""
        cursor = self.buffer.get_iter_at_mark(self.buffer.get_insert())
        start = cursor.copy()
        start.set_line_offset(0)
        found = TYPED_EMOJI.search(self.buffer.get_text(start, cursor, False))
        if found is None:
            return None
        return cursor.get_offset() - len(found.group(1)) - 1, found.group(1)

    def offer_emoji(self) -> bool:
        """Emoji named like the ":word" being typed, above the field (the emoji panel's own
        list and ranking: your most used first among equally good). False: none offered."""
        typed = self.typed_emoji()
        if typed is None or typed[0] == self.mention_shut:
            return False
        found = emoji_matching(typed[1])
        if not found:
            return False
        self.mention_at = typed[0]
        while row := self.mention_list.get_first_child():
            self.mention_list.remove(row)
        for glyph, name in found:
            line = box(False, spacing=10)
            line.append(label(glyph, "suggested-emoji", xalign=0.5, width_chars=2))
            line.append(label(name, ellipsize=Pango.EllipsizeMode.END, max_width_chars=1, hexpand=True))
            row = Gtk.ListBoxRow(child=line, can_focus=False)
            row.emoji = (glyph, name)
            self.mention_list.append(row)
        self.mention_list.set_visible(True)
        self.mention_scroller.set_visible(True)
        self.mention_scroller.get_vadjustment().set_value(0)
        self.mention_list.select_row(self.mention_list.get_row_at_index(0))
        return True

    def put_emoji(self, glyph: str) -> None:
        """The ":word" being typed, made the emoji."""
        typed = self.typed_emoji()
        if typed is None:
            return
        start = self.buffer.get_iter_at_offset(typed[0])
        end = self.buffer.get_iter_at_mark(self.buffer.get_insert())
        self.buffer.delete(start, end)
        self.buffer.insert_at_cursor(glyph)
        used_emoji(glyph)
        self.offer_members()

    def choose_row(self, row) -> None:
        """A row of the list above the field: a member to mention, or an emoji."""
        if getattr(row, "emoji", None):
            self.put_emoji(row.emoji[0])
        else:
            self.mention(row.member)

    def offer_members(self) -> None:
        """Members whose name has a word starting as typed after "@", above the field (else
        emoji, for a ":word")."""
        typed = self.typed_mention() if self.on_members is not None else None
        if typed is not None and typed[0] != self.mention_shut and self.members is None:
            self.members = []  # (asked; until they come, there are none)

            def got(members) -> None:
                self.members = members
                self.offer_members()
            self.on_members(got)
        shown = []
        if typed is not None and typed[0] != self.mention_shut:
            want = typed[1].casefold()
            for member in self.members or ():
                words = member[1].removeprefix("~\u202f").casefold().split() + ([member[0]] if member[0] == "all" else [])
                if not want or any(word.startswith(want) for word in words) or member[1].casefold().startswith(want):
                    shown.append(member)
        if not shown and self.offer_emoji():
            return
        self.mention_at = typed[0] if typed else None
        while row := self.mention_list.get_first_child():
            self.mention_list.remove(row)
        for member in shown:
            line = box(False, spacing=10)
            avatar = Avatar(MENTION_AVATAR)
            avatar.set("@" if member[0] == "all" else member[1].removeprefix("~\u202f"), "")
            line.append(avatar)
            line.append(label(member[1], ellipsize=Pango.EllipsizeMode.END, max_width_chars=1, hexpand=True))
            if member[0] == "all":
                line.append(label("@all", "sub"))
            row = Gtk.ListBoxRow(child=line, can_focus=False)
            row.member = member
            self.mention_list.append(row)
        self.mention_list.set_visible(bool(shown))
        self.mention_scroller.set_visible(bool(shown))
        self.mention_scroller.get_vadjustment().set_value(0)
        if shown:
            self.mention_list.select_row(self.mention_list.get_row_at_index(0))

    def move_choice(self, step: int) -> None:
        row = self.mention_list.get_selected_row()
        index = (row.get_index() if row else -1) + step
        count = len(list(self.mention_list))
        if not count:
            return
        chosen = self.mention_list.get_row_at_index(index % count)
        self.mention_list.select_row(chosen)
        # kept in sight (the typing stays in the field: the row isn't given the focus)
        found, bounds = chosen.compute_bounds(self.mention_list)
        if found:
            seen = self.mention_scroller.get_vadjustment()
            top, bottom = bounds.get_y(), bounds.get_y() + bounds.get_height()
            if top < seen.get_value():
                seen.set_value(top)
            elif bottom > seen.get_value() + seen.get_page_size():
                seen.set_value(bottom - seen.get_page_size())

    def mention(self, member: tuple) -> None:
        """Put this member in for the "@" being typed."""
        typed = self.typed_mention()
        if typed is None:
            return
        if member[0] == "all":  # everyone: written as WhatsApp writes it
            name = "all"
        else:
            name = member[1].removeprefix("~\u202f")
            self.picked[name] = member[0].split("@")[0]
        start = self.buffer.get_iter_at_offset(typed[0])
        end = self.buffer.get_iter_at_mark(self.buffer.get_insert())
        self.buffer.delete(start, end)
        self.buffer.insert_at_cursor(f"@{name} ")
        self.focus()

    # ── what rides along ──

    @staticmethod
    def empty(strip: Gtk.Box) -> None:
        while child := strip.get_first_child():
            strip.remove(child)

    @staticmethod
    def closer(tip: str, fn) -> Gtk.Button:
        button = Gtk.Button(label=GLYPH_CLOSE, css_classes=["icon"], valign=Gtk.Align.CENTER, tooltip_text=tip)
        button.connect("clicked", lambda _b: fn(None))
        return button

    def reply_to(self, message: dict | None) -> None:
        """The next send answers this message (None: no message)."""
        self.replying = message
        self.empty(self.reply_strip)
        self.reply_strip.set_visible(message is not None)
        if message is None:
            return
        who = "You" if message["me"] else (message.get("name") or "them")
        words = box(True, hexpand=True, valign=Gtk.Align.CENTER)
        words.append(label(f"Replying to {who}", "sub"))
        words.append(label(" ".join(message.get("text", "").split()), ellipsize=Pango.EllipsizeMode.END,
                           max_width_chars=1, hexpand=True))
        self.reply_strip.append(words)
        self.reply_strip.append(self.closer("Don't reply to it", self.reply_to))
        self.focus()

    def edit(self, message: dict | None, keep_text: bool = False) -> None:
        """Put one of your messages in the field to change; the next send changes it
        (None: leave it as it is)."""
        was, self.editing = self.editing, message
        self.empty(self.edit_strip)
        self.edit_strip.set_visible(message is not None)
        if message is None:
            if was is not None and not keep_text:
                self.buffer.set_text("")
            self.on_typed()
            return
        self.reply_to(None)
        self.attach(None)
        words = box(True, hexpand=True, valign=Gtk.Align.CENTER)
        words.append(label("Editing your message", "sub"))
        words.append(label(" ".join(message.get("text", "").split()), ellipsize=Pango.EllipsizeMode.END,
                           max_width_chars=1, hexpand=True))
        self.edit_strip.append(words)
        self.edit_strip.append(self.closer("Leave it as it is", self.edit))
        # the names it mentions go out as mentions again
        for name, chat_id in zip(message.get("mentions", []), message.get("mention_ids", [])):
            if chat_id and not chat_id.endswith("@g.us"):
                self.picked[name] = chat_id.split("@")[0]
        self.buffer.set_text(message.get("text", ""))
        self.buffer.place_cursor(self.buffer.get_end_iter())
        self.focus()

    # ── a voice message ──

    def record(self) -> None:
        """Start speaking a voice message: the send button sends it, the x drops it."""
        if self.recording or self.on_record is None:
            return
        self.recording = time.monotonic()
        self.empty(self.record_strip)
        self.record_strip.append(label("●", "dot"))
        self.record_clock = label("Recording 0:00", "num", hexpand=True)
        self.record_strip.append(self.record_clock)
        self.record_strip.append(self.closer("Drop it", lambda _none: self.record_end("cancel")))
        self.record_strip.set_visible(True)

        def tick() -> bool:
            spoken = int(time.monotonic() - self.recording)
            self.record_clock.set_label(f"Recording {spoken // 60}:{spoken % 60:02}")
            return GLib.SOURCE_CONTINUE
        self.record_timer = GLib.timeout_add_seconds(1, tick)
        self.on_typed()
        self.on_record("start")

    def record_end(self, how: str) -> None:
        """The recording ends: "send" it, or "cancel"."""
        if not self.recording:
            return
        self.recording = 0
        if self.record_timer:
            GLib.source_remove(self.record_timer)
            self.record_timer = 0
        self.record_strip.set_visible(False)
        self.on_typed()
        self.on_record(how)

    def attach(self, path: str | None) -> None:
        """Hold `path` to go with the next send (None: nothing held)."""
        self.attachment = path
        self.empty(self.attached)
        self.attached.set_visible(path is not None)
        if path is not None:
            texture = None
            if path.lower().endswith(PICTURES):
                try:  # (small: a photo whole would be tens of MB as a texture)
                    pixbuf = GdkPixbuf.Pixbuf.new_from_file_at_scale(path, THUMB * 2, THUMB * 2, True)
                    texture = Gdk.Texture.new_for_pixbuf(pixbuf)
                except GLib.Error:
                    texture = None
            if texture is not None:
                self.attached.append(Photo(texture, texture.get_width() // 2, texture.get_height() // 2,
                                           valign=Gtk.Align.CENTER))
            else:
                self.attached.append(label(KIND_GLYPHS["document"], "glyph", "kind"))
            try:
                size = os.path.getsize(path)
            except OSError:
                size = 0
            words = box(True, hexpand=True, valign=Gtk.Align.CENTER)
            words.append(label(os.path.basename(path), ellipsize=Pango.EllipsizeMode.MIDDLE, max_width_chars=1,
                               hexpand=True))
            words.append(label(size_text(size), "sub"))
            self.attached.append(words)
            self.attached.append(self.closer("Don't send it", self.attach))
        self.on_typed()

    # ── how a file gets here ──

    def choose_file(self) -> None:
        dialog = Gtk.FileDialog(title="Send a photo or a file")

        def chosen(dialog, result):
            try:
                self.attach(dialog.open_finish(result).get_path())
            except GLib.Error:
                pass  # cancelled
            self.focus()
        dialog.open(self.get_root(), None, chosen)

    def accept_drops(self, widget: Gtk.Widget) -> None:
        """A file dropped anywhere on `widget` (the conversation) is attached."""
        drop = Gtk.DropTarget.new(Gdk.FileList, Gdk.DragAction.COPY)

        def dropped(_target, files, _x, _y) -> bool:
            widget.remove_css_class("dropping")
            paths = [f.get_path() for f in files.get_files() if f.get_path()]
            if not paths or not self.get_sensitive():
                return False
            self.attach(paths[0])
            self.focus()
            return True
        drop.connect("drop", dropped)
        drop.connect("enter", lambda *_a: widget.add_css_class("dropping") or Gdk.DragAction.COPY)
        drop.connect("leave", lambda *_a: widget.remove_css_class("dropping"))
        widget.add_controller(drop)

    def on_paste(self, field) -> None:
        """A copied file or picture is attached; text pastes as text."""
        clipboard = field.get_clipboard()
        formats = clipboard.get_formats()
        if formats.contain_gtype(Gdk.FileList):
            field.stop_emission_by_name("paste-clipboard")

            def got_files(clipboard, result):
                try:
                    files = clipboard.read_value_finish(result).get_files()
                except GLib.Error:
                    return
                if files and files[0].get_path():
                    self.attach(files[0].get_path())
            clipboard.read_value_async(Gdk.FileList, GLib.PRIORITY_DEFAULT, None, got_files)
        elif formats.contain_gtype(Gdk.Texture) and not formats.contain_gtype(str):
            field.stop_emission_by_name("paste-clipboard")

            def got_picture(clipboard, result):
                try:
                    texture = clipboard.read_texture_finish(result)
                except GLib.Error:
                    return
                if texture is None:
                    return
                os.makedirs(PASTED, exist_ok=True)
                path = os.path.join(PASTED, time.strftime("Pasted %Y-%m-%d %H.%M.%S.png"))
                if texture.save_to_png(path):
                    self.attach(path)
            clipboard.read_texture_async(None, got_picture)
