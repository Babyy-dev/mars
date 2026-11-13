"""The inbox's own look, the same in the peek panel and the Inbox window (each panel's CSS
is scoped to its own window, so both take this), and the small things both say the same
way: a time, a chat's glyphs, a message's text as markup."""

import re
import time

from gi.repository import GLib

from mars_shell.shared.tokens import (CAPTION, CONTROL, FILL, FONT_MONO, HOVER, INNER, PILL, SECONDARY, SECONDARY_ALPHA,
                                      SELECTED, SMALL, STATE_MS, TERTIARY_ALPHA, TRACK_ALPHA)

GLYPH_INBOX = "\U000F0361"     # a speech bubble
GLYPH_MUTED = "\U000F009B"     # a bell, struck through
GLYPH_PIN = "\U000F0403"
GLYPH_SEND = "\U000F048A"
GLYPH_ATTACH = "\U000F03E2"    # a paperclip
GLYPH_CLOSE = "\U000F0156"
GLYPH_PLAY = "\U000F040A"
GLYPH_PAUSE = "\U000F03E4"
GLYPH_REPLY = "\U000F045A"     # an arrow turning back
GLYPH_REACT = "\U000F01F5"     # a smiling face
GLYPH_MORE = "\U000F01D8"      # three dots
GLYPH_MIC = "\U000F036C"
EDIT_FOR_S = 15 * 60           # how long a sent message can still be changed
DELETE_FOR_S = 2 * 86400       # and deleted for everyone
REACTIONS = ("👍", "❤️", "😂", "😮", "😢", "🙏")
GLYPH_OPEN = "\U000F03CC"      # an arrow out of a box: the full window
GLYPH_SEARCH = "\U000F0349"
GLYPH_SENDING = "\U000F0150"   # a clock
GLYPH_SENT = "\U000F012C"      # one check
GLYPH_DELIVERED = "\U000F012D"  # two
GLYPH_FAILED = "\U000F0026"    # an alert triangle
KIND_GLYPHS = {"image": "\U000F02E9", "video": "\U000F0567", "voice": "\U000F036C", "audio": "\U000F0387",
               "document": "\U000F0219", "sticker": "\U000F0785", "location": "\U000F034E",
               "contact": "\U000F0004", "poll": "\U000F0420", "call": "\U000F03F2",
               "deleted": "\U000F073A", "once": "\U000F0209"}  # (a circle, struck through)

# a message's status, as the daemons number it
SENDING, SENT, DELIVERED, READ, FAILED = 0, 1, 2, 3, 9

CSS = f"""
/* a chat in a list */
.chat {{ padding: 0 10px; min-height: 56px; border-radius: {INNER}px; transition: background-color {STATE_MS}ms ease; }}
.chat:hover {{ background-color: alpha(@fg, {HOVER}); }}
.chat.chosen {{ background-color: alpha(@fg, {SELECTED}); }}
.chat avatar {{ margin-right: 10px; }}
.chat .name {{ font-weight: 500; }}
.chat.unread .name {{ font-weight: 700; }}
.chat.unread .sub {{ color: alpha(@fg, 0.85); }}
.chat .when {{ font-size: {CAPTION}px; color: alpha(@fg, {TERTIARY_ALPHA}); }}
.chat .tail {{ margin-left: 8px; }}
.chat .muted, .chat .pin {{ font-size: {SECONDARY}px; min-width: 0; color: alpha(@fg, {TERTIARY_ALPHA}); }}
.chat .count.at {{ font-weight: 700; }}  /* something unread names you */
/* to the message that names you, over the conversation's corner */
button.jump-mention {{
  margin: 0 10px 10px 0; min-width: 34px; min-height: 34px; border-radius: {PILL}px; padding: 0;
  background-color: @accent; color: @bg; font-weight: 700; font-size: 15px;
}}
.chat .count.marked {{ min-width: 10px; min-height: 10px; padding: 0; }}  /* marked unread: a dot, no number */

/* a conversation */
.thread-head {{ padding: 2px 4px 8px; }}
.thread-head avatar {{ margin: 0 10px 0 4px; }}
.messages {{ padding: 4px 2px 8px; }}
.day {{ font-size: {CAPTION}px; color: alpha(@fg, {TERTIARY_ALPHA}); margin: 10px 0 6px; }}
.msg {{ margin-top: 6px; }}
.msg.run {{ margin-top: 2px; }}  /* another from the same sender, right after */
/* answer it, react to it: beside the bubble while the pointer is on its row */
.msg .acts {{ opacity: 0; margin: 0 4px; transition: opacity {STATE_MS}ms ease; }}
.msg:hover .acts {{ opacity: 1; }}
.bubble {{ padding: 6px 10px 5px; border-radius: {INNER}px; background-color: alpha(@fg, {FILL}); }}
.bubble.mine {{ background-color: alpha(@accent, 0.22); }}
.bubble .who {{ font-size: {SECONDARY}px; font-weight: 600; color: alpha(@fg, {SECONDARY_ALPHA}); }}
.bubble .stamp {{ font-size: {CAPTION}px; color: alpha(@fg, {TERTIARY_ALPHA}); margin-left: 10px; }}
.bubble .stamp.read {{ color: @accent; }}
.bubble .text link {{ color: @accent; }}
.bubble .stamp.failed {{ color: @red; }}
.bubble .quote {{
  font-size: {SECONDARY}px; color: alpha(@fg, {SECONDARY_ALPHA}); padding: 3px 8px; margin: 1px 0 4px;
  border-left: 2px solid alpha(@fg, 0.3); border-radius: 2px;
}}
.bubble .reacts {{
  font-size: {SECONDARY}px; margin: 4px 0 1px; padding: 1px 7px; border-radius: {PILL}px;
  background-color: alpha(@fg, {FILL}); color: alpha(@fg, 0.85);
}}
/* a voice note: its button, and how far it has played */
.bubble button.play {{ min-width: 28px; min-height: 28px; margin-right: 8px; border-radius: {PILL}px; background-color: alpha(@fg, {FILL}); }}
.bubble button.play label {{ font-size: 15px; color: @fg; }}
.bubble played {{ margin-right: 10px; color: @fg; }}
.bubble .kind {{ font-size: 14px; min-width: 0; margin-right: 6px; color: alpha(@fg, 0.7); }}
.bubble.deleted .text, .bubble.deleted .kind {{ font-style: italic; color: alpha(@fg, {SECONDARY_ALPHA}); }}
.bubble.big .text {{ font-size: 30px; }}  /* nothing but an emoji or three */
.bubble picture {{ border-radius: {CONTROL}px; margin: 2px 0 4px; background-color: alpha(@fg, 0.06); }}
.bubble .shot {{ margin: 0 -6px 0; }}  /* a picture reaches nearly to the bubble's edges */
.bubble.sticker {{ background-color: transparent; padding: 0; }}
.bubble.sticker picture {{ background-color: transparent; }}
/* how long a video is (and how big, until it's here); "GIF" on one that isn't moving */
.bubble .badge {{
  font-size: {CAPTION}px; margin: 6px; padding: 1px 7px; border-radius: {PILL}px;
  background-color: alpha(black, 0.5); color: white;
}}
.bubble .playmark.fetched {{ font-size: 13px; font-weight: 600; }}  /* how much has come */
.bubble .playmark {{
  font-size: 22px; min-width: 46px; min-height: 46px; border-radius: 23px;
  background-color: alpha(black, 0.45); color: white;
}}
.composer {{ margin-top: 6px; }}
.composer button.icon {{ margin-left: 6px; min-width: 30px; min-height: 30px; }}
.composer button.icon.attach {{ margin: 0 6px 0 0; }}
/* a file waiting to be sent, above the field */
.attached {{ margin-top: 6px; padding: 6px 6px 6px 10px; border-radius: {CONTROL}px; background-color: alpha(@fg, {FILL}); }}
.attached picture {{ border-radius: {SMALL}px; margin-right: 10px; }}
.attached .kind {{ font-size: 16px; min-width: 0; margin-right: 10px; }}
.attached.acting flowbox {{ margin-right: 6px; }}
.attached.acting flowboxchild {{ padding: 2px; }}
.attached.recording .dot {{ color: @red; margin-right: 8px; }}
/* forwarding: where to (more.py) */
.forwarding {{ margin-top: 6px; padding: 8px; border-radius: {CONTROL}px; background-color: alpha(@fg, {FILL}); }}
.forwarding entry {{ margin: 6px 0 4px; }}
/* a group's members, offered as "@" is typed */
list.rows.mentioning {{ margin-top: 6px; padding: 4px; border-radius: {CONTROL}px; background-color: alpha(@fg, {FILL}); }}
list.rows.mentioning > row {{ padding: 5px 8px; }}
/* who is typing, above the field */
.about {{ font-size: {SECONDARY}px; color: alpha(@fg, {SECONDARY_ALPHA}); margin: 4px 4px 0; }}
.attached.reacting button.emoji {{ min-width: 34px; min-height: 30px; }}
.attached.reacting button.emoji label {{ font-family: inherit; font-size: 17px; color: @fg; }}
.thread.dropping, .dropping {{ background-color: alpha(@fg, {HOVER}); border-radius: {INNER}px; }}
.composer button.icon label {{ font-size: 15px; }}
.vacant {{ min-height: 160px; }}

/* the call card (call.py) */
.call .callhead {{ margin: 4px 4px 12px 6px; }}
.call .callhead avatar {{ margin-right: 12px; }}
.call button.glyphed label {{ font-family: {FONT_MONO}; font-size: 14px; }}
"""

LINK = re.compile(r"(https?://[^\s<>\"']+[^\s<>\"'.,;:!?)\]])")
# *bold* _italic_ ~struck~ `code`, as the chat apps write them: marks that hug their text
MARKS = (("*", "b"), ("_", "i"), ("~", "s"), ("`", "tt"))
EMOJI_ONLY = re.compile(
    r"^(?:[\U0001F000-\U0001FAFF☀-➿⬀-⯿‍️\U0001F1E6-\U0001F1FF\U000E0020-\U000E007F]){1,12}$")


def markup(text: str, mentions=()) -> str:
    """A message's text as Pango markup: links clickable, the people it mentions ("@Asha",
    the names the daemon put in: `mentions`) set apart as links to "mention:<their index>", the chat apps' *bold* and friends
    (not inside a link or a name: an address keeps its underscores)."""
    parts = LINK.split(GLib.markup_escape_text(text))
    # each name once, the longest first ("@Asha K" before "@Asha"); a link to which it was
    index = {}
    for i, name in enumerate(mentions):
        if name:
            index.setdefault(GLib.markup_escape_text(name), i)
    names = sorted(index, key=len, reverse=True)
    named = re.compile("@(" + "|".join(map(re.escape, names)) + r")(?!\w)") if names else None
    for i, part in enumerate(parts):
        if i % 2:
            parts[i] = f'<a href="{part}">{part}</a>'
            continue
        pieces = named.split(part) if named else [part]
        for j, piece in enumerate(pieces):
            if j % 2:  # a name: a link (for the accent, and to open their chat)
                pieces[j] = (f'<a href="mention:{index[piece]}"><span underline="none" weight="600">'
                             f'@{piece}</span></a>')
                continue
            for mark, tag in MARKS:
                m = re.escape(mark)
                piece = re.sub(rf"(?<![\w{m}]){m}(?=\S)([^{m}\n]+?)(?<=\S){m}(?![\w{m}])", rf"<{tag}>\1</{tag}>", piece)
            pieces[j] = piece
        parts[i] = "".join(pieces)
    return "".join(parts)


def big(text: str) -> bool:
    """Only emoji, and few: shown large."""
    return bool(EMOJI_ONLY.match(text.strip())) and len(text.strip()) <= 12


def day_start(t: float) -> float:
    return time.mktime(time.localtime(t)[:3] + (0, 0, 0, 0, 0, -1))


def days_ago(t: float) -> int:
    return round((day_start(time.time()) - day_start(t)) / 86400)


def when(t: float) -> str:
    """A chat's last message: the time today, then "Yesterday", the weekday, the date."""
    if not t:
        return ""
    days = days_ago(t)
    if days <= 0:
        return time.strftime("%H:%M", time.localtime(t))
    if days == 1:
        return "Yesterday"
    if days < 7:
        return time.strftime("%a", time.localtime(t))
    return time.strftime("%-d %b", time.localtime(t))


def day_name(t: float) -> str:
    days = days_ago(t)
    if days <= 0:
        return "Today"
    if days == 1:
        return "Yesterday"
    if days < 7:
        return time.strftime("%A", time.localtime(t))
    return time.strftime("%-d %B %Y" if days > 300 else "%A %-d %B", time.localtime(t))
