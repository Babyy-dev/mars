"""Composer: the field a conversation is answered in, and what rides along with a send:

    Replying to Asha: "That ridge looks steep"      [x]    the message it answers
    [picture] IMG_2041.jpg · 2.1 MB                 [x]    a photo or a file
    👍 ❤️ 😂 😮 😢 🙏                                [x]    or, instead, an emoji for a message
    Copy  Forward  Edit  Delete for everyone ...    [x]    or what else to do with one
    Editing your message: "See you at six"          [x]    whose text is in the field to change
    ● Recording 0:07                                [x]    a voice message being spoken
    [clip] [ Message                              ] [send, or a microphone while it's empty]

Enter sends, Shift+Enter makes a line; the field grows to a few lines, then scrolls. A file
gets here by the clip button (a file chooser), by pasting a copied file or picture, or by
being dropped on the conversation; the text is then its caption. Escape steps out of a
reply, a reaction or a held file before it does anything else (step_back()).

Typing is told as it happens (on_typing("typing"), then "" once it stops), for the other
side's "typing…".

It holds no service: on_send(text, path, reply_to), on_react(message_id, emoji),
on_edit(message_id, text), on_act("forward" | "delete-all" | "delete-me", message),
on_typing(what) and on_record("start" | "send" | "cancel") are the conversation's (thread.py)."""

import os
import time

from gi.repository import Gdk, GdkPixbuf, GLib, Gtk, Pango

from mars_shell.shared.rows import box, label

from .photo import Photo
from .look import (DELETE_FOR_S, EDIT_FOR_S, GLYPH_ATTACH, GLYPH_CLOSE, GLYPH_MIC, GLYPH_SEND, KIND_GLYPHS,
                   REACTIONS)

FIELD_LINES = 5      # the field grows to this many lines, then scrolls
THUMB = 40           # px, a file waiting to be sent
PICTURES = (".jpg", ".jpeg", ".png", ".webp", ".gif")
TYPING_EVERY_S = 8   # "typing" is said again this often while it goes on
TYPING_IDLE_S = 5    # and taken back after this long without a key
PASTED = os.path.join(GLib.get_user_cache_dir(), "mars/inbox/pasted")  # pictures pasted from the clipboard


def size_text(size: int) -> str:
    return f"{size / 1e6:.1f} MB" if size >= 1e5 else f"{max(1, round(size / 1e3))} kB"


class Composer(Gtk.Box):
    """attach_button=False: no button for the file chooser (a layer that holds the keyboard
    would keep it from the chooser's window); pasting and dropping still attach."""

    def __init__(self, on_send, on_react, attach_button: bool = True, on_edit=None, on_act=None, on_typing=None,
                 on_record=None):
        super().__init__(orientation=Gtk.Orientation.VERTICAL)
        self.on_send, self.on_react = on_send, on_react
        self.on_edit, self.on_act, self.on_typing, self.on_record = on_edit, on_act, on_typing, on_record
        self.editing = None     # one of your messages, its text in the field to change
        self.recording = 0      # when the voice message being spoken began (0: none)
        self.record_timer = 0
        self.typing_told = 0.0  # when "typing" was last said (0: not said, or taken back)
        self.typing_timer = 0
        self.attachment = None  # a file to send with (or instead of) the text
        self.replying = None    # the message the next send answers
        self.attached = box(False, "attached", visible=False)
        self.reply_strip = box(False, "attached", visible=False)
        self.react_strip = box(False, "attached", "reacting", visible=False)
        self.act_strip = box(False, "attached", "acting", visible=False)
        self.edit_strip = box(False, "attached", visible=False)
        self.record_strip = box(False, "attached", "recording", visible=False)
        for strip in (self.reply_strip, self.attached, self.react_strip, self.act_strip, self.edit_strip,
                      self.record_strip):
            self.append(strip)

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
                            tooltip_text="Send a photo or a file (or paste one, or drop it here)",
                            visible=attach_button)
        attach.connect("clicked", lambda _b: self.choose_file())
        self.mic_button = Gtk.Button(label=GLYPH_MIC, css_classes=["icon"], valign=Gtk.Align.END,
                                     tooltip_text="Record a voice message", visible=on_record is not None)
        self.mic_button.connect("clicked", lambda _b: self.record())
        row = box(False, "composer")
        row.append(attach)
        row.append(over)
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

    def tell_typing(self, typing: bool) -> None:
        """Say "typing" as it starts and every so often while it goes on; take it back once
        nothing has been typed for a while, or there is nothing left."""
        if self.on_typing is None:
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
        if keyval in (Gdk.KEY_Return, Gdk.KEY_KP_Enter) and not state & Gdk.ModifierType.SHIFT_MASK:
            self.send()
            return True
        return False

    def send(self) -> None:
        if self.recording:
            return self.record_end("send")
        text, path = self.text().strip(), self.attachment
        if self.editing is not None:
            message, self.typing_told = self.editing, 0.0
            self.clear()
            if text and text != message.get("text", "").strip() and self.on_edit:
                self.on_edit(message["id"], text)
            return
        if not text and path is None:
            return
        self.typing_told = 0.0  # (the message itself ends the "typing…" over there)
        reply = self.replying["id"] if self.replying else ""
        self.clear()
        self.on_send(text, path, reply)

    def clear(self) -> None:
        """Empty, with nothing riding along (after a send; as a conversation closes)."""
        self.buffer.set_text("")
        self.attach(None)
        self.reply_to(None)
        self.react_to(None)
        self.act_on(None)
        self.edit(None, keep_text=True)
        self.record_end("cancel")
        self.say(None)

    def restore(self, text: str, path: str | None) -> None:
        """Put back what a send that failed took, unless something new was typed since."""
        if not self.text() and self.attachment is None:
            self.buffer.set_text(text)
            self.attach(path)

    def step_back(self) -> bool:
        """Escape: out of a reply, a reaction or a held file first. False if there was none."""
        held = (self.replying is not None or self.react_strip.get_visible() or self.attachment is not None
                or self.act_strip.get_visible() or self.editing is not None or bool(self.recording))
        if not held:
            return False
        self.reply_to(None)
        self.react_to(None)
        self.act_on(None)
        self.edit(None)
        self.record_end("cancel")
        self.attach(None)
        return True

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
        self.react_to(None)
        who = "You" if message["me"] else (message.get("name") or "them")
        words = box(True, hexpand=True, valign=Gtk.Align.CENTER)
        words.append(label(f"Replying to {who}", "sub"))
        words.append(label(" ".join(message.get("text", "").split()), ellipsize=Pango.EllipsizeMode.END,
                           max_width_chars=1, hexpand=True))
        self.reply_strip.append(words)
        self.reply_strip.append(self.closer("Don't reply to it", self.reply_to))
        self.focus()

    def react_to(self, message: dict | None) -> None:
        """Offer the emoji to answer this message with (None: put them away)."""
        self.empty(self.react_strip)
        self.react_strip.set_visible(message is not None)
        if message is None:
            return
        self.reply_to(None)
        self.act_on(None)
        row = box(False, hexpand=True, spacing=2)
        for emoji in REACTIONS:
            button = Gtk.Button(label=emoji, css_classes=["icon", "emoji"], focusable=False)
            button.connect("clicked", lambda _b, emoji=emoji: (self.on_react(message["id"], emoji),
                                                               self.react_to(None)))
            row.append(button)
        self.react_strip.append(row)
        self.react_strip.append(self.closer("Don't react", self.react_to))

    def act_on(self, message: dict | None) -> None:
        """Offer what else can be done with this message (None: put it away): copy it,
        send it on, change it (yours, for a quarter of an hour), delete it."""
        self.empty(self.act_strip)
        self.act_strip.set_visible(message is not None)
        if message is None:
            return
        self.reply_to(None)
        self.react_to(None)
        age = time.time() - message.get("ts", 0)
        local = message["id"].startswith("call-")  # (a call's line: nothing WhatsApp knows of)
        choices = []
        if message.get("text") and message.get("kind", "text") == "text":
            choices.append(("Copy", lambda: self.get_clipboard().set(message["text"])))
        deleted = message.get("kind") == "deleted"  # (for everyone: only our own copy is left to remove)
        if not local and not deleted and self.on_act:
            choices.append(("Forward", lambda: self.on_act("forward", message)))
        if message["me"] and message.get("kind", "text") == "text" and age < EDIT_FOR_S and self.on_edit:
            choices.append(("Edit", lambda: self.edit(message)))
        if message["me"] and not local and not deleted and age < DELETE_FOR_S and self.on_act:
            choices.append(("Delete for everyone", lambda: self.on_act("delete-all", message)))
        if self.on_act:
            choices.append(("Delete for me", lambda: self.on_act("delete-me", message)))
        flow = Gtk.FlowBox(selection_mode=Gtk.SelectionMode.NONE, hexpand=True, max_children_per_line=6,
                           min_children_per_line=2, homogeneous=False, valign=Gtk.Align.CENTER,
                           halign=Gtk.Align.START, column_spacing=2)
        for name, call in choices:
            button = Gtk.Button(label=name, css_classes=["pill"], focusable=False)
            button.connect("clicked", lambda _b, call=call: (self.act_on(None), call()))
            flow.append(button)
        holder = box(False, hexpand=True)
        holder.append(flow)
        self.act_strip.append(holder)
        self.act_strip.append(self.closer("Leave it", self.act_on))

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
        self.react_to(None)
        self.act_on(None)
        self.attach(None)
        words = box(True, hexpand=True, valign=Gtk.Align.CENTER)
        words.append(label("Editing your message", "sub"))
        words.append(label(" ".join(message.get("text", "").split()), ellipsize=Pango.EllipsizeMode.END,
                           max_width_chars=1, hexpand=True))
        self.edit_strip.append(words)
        self.edit_strip.append(self.closer("Leave it as it is", self.edit))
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
