"""The inbox's own look, the same in the peek panel and the Inbox window (each panel's CSS
is scoped to its own window, so both take this), and the small things both say the same
way: a time, a chat's glyphs, a message's text as markup."""

import re
import time

from gi.repository import GLib, Pango

from mars_shell.shared.tokens import (BODY, CAPTION, CONTROL, FILL, FONT_MONO, HOVER, INNER, PILL, SECONDARY, SECONDARY_ALPHA,
                                      SELECTED, SMALL, STATE_MS, TERTIARY_ALPHA, TRACK_ALPHA)

GLYPH_INBOX = "\U000F0361"     # a speech bubble
GLYPH_MUTED = "\U000F009B"     # a bell, struck through
GLYPH_PIN = "\U000F0403"
GLYPH_DOWN = "\U000F0140"    # a chevron pointing down
GLYPH_SEND = "\U000F048A"
GLYPH_ATTACH = "\U000F03E2"    # a paperclip
GLYPH_CLOSE = "\U000F0156"
GLYPH_PLAY = "\U000F040A"
GLYPH_PAUSE = "\U000F03E4"
GLYPH_REPLY = "\U000F045A"     # an arrow turning back
GLYPH_REACT = "\U000F01F5"     # a smiling face
GLYPH_PLUS = "\U000F0415"
GLYPH_MORE = "\U000F01D8"      # three dots
GLYPH_MIC = "\U000F036C"
EDIT_FOR_S = 15 * 60           # how long a sent message can still be changed
DELETE_FOR_S = 2 * 86400       # and deleted for everyone
PIN_FOR = (("24 hours", 86400), ("7 days", 7 * 86400), ("30 days", 30 * 86400))  # as WhatsApp offers
MUTE_FOR = (("8 hours", 8 * 3600), ("7 days", 7 * 86400), ("Always", -1))           # and these
REACTIONS = ("👍", "❤️", "😂", "😮", "😢", "🙏")
FACE = 28                      # px: a person's face in a list (a group's members, who's on a call)
REACTION_KEY = 34              # px: one of them to pick (reactions.py)
REACTION_EMOJI = 20            # px: an emoji offered to pick (a reaction, a ":word" one)
GLYPH_OPEN = "\U000F03CC"      # an arrow out of a box: the full window
GLYPH_SEARCH = "\U000F0349"
GLYPH_SENDING = "\U000F0150"   # a clock
GLYPH_SENT = "\U000F012C"      # one check
GLYPH_DELIVERED = "\U000F012D"  # two
GLYPH_FAILED = "\U000F0026"    # an alert triangle
KIND_GLYPHS = {"image": "\U000F02E9", "video": "\U000F0567", "voice": "\U000F036C", "audio": "\U000F0387",
               "document": "\U000F0219", "sticker": "\U000F0785", "location": "\U000F034E",
               "contact": "\U000F0004", "poll": "\U000F0756", "call": "\U000F03F2",
               "deleted": "\U000F073A", "once": "\U000F0209"}  # (a circle, struck through)

# a message's status, as the daemons number it
SENDING, SENT, DELIVERED, READ, FAILED = 0, 1, 2, 3, 9

CSS = f"""
/* a chat in a list */
.chat {{ padding: 0 10px; min-height: 64px; border-radius: {INNER}px; transition: background-color {STATE_MS}ms ease; }}
.chat:hover, .chat.held {{ background-color: alpha(@fg, {HOVER}); }}  /* (held: its menu is open) */
.chat.chosen {{ background-color: alpha(@fg, {SELECTED}); }}
.chat avatar {{ margin-right: 12px; }}
.chat .name {{ font-weight: 500; }}
.chat.unread .name {{ font-weight: 700; }}
.chat.unread .sub {{ color: alpha(@fg, 0.85); }}
.chat .when {{ font-size: {CAPTION}px; color: alpha(@fg, {TERTIARY_ALPHA}); }}
.chat .tail {{ margin-left: 8px; }}
.chat .marks {{ min-height: 18px; }}  /* a .count's height */
.chat .muted, .chat .pin {{ font-size: {SECONDARY}px; min-width: 0; color: alpha(@fg, {TERTIARY_ALPHA}); }}
.chat .count.at {{ font-weight: 700; }}  /* something unread names you */
.chat label.draft {{ color: @accent; font-weight: 500; }}  /* "Draft:", before what you left written there */
/* waiting for you: the accent (a muted chat's stays quiet) */
.chat .count:not(.quiet) {{ background-color: @accent; color: @bg; }}
/* to the message that names you, over the conversation's corner */
button.jump-mention {{
  margin: 0 10px 10px 0; min-width: 34px; min-height: 34px; border-radius: {PILL}px; padding: 0;
  background-color: @accent; color: @bg; font-weight: 700; font-size: 15px;
}}
/* sharing a place: found by name */
.attached.placing {{ padding: 8px 10px 10px; }}
.placing .title {{ font-weight: 600; }}
.placing entry {{ margin-top: 6px; }}
.placing > .sub {{ margin: 8px 4px 0; }}
.placing .places {{ margin-top: 4px; }}
.placing button.place {{ padding: 6px 8px; border-radius: {INNER}px; }}
.placing button.place .sub {{ font-size: {CAPTION}px; }}

/* group members, told apart by colour: their names, the discs of their initials */
.bubble .who.hue-0, .msg avatar.face.hue-0 {{ color: mix(@fg, #e5737f, 0.78); }}
.bubble .who.hue-1, .msg avatar.face.hue-1 {{ color: mix(@fg, #f0a35e, 0.78); }}
.bubble .who.hue-2, .msg avatar.face.hue-2 {{ color: mix(@fg, #d9c25b, 0.78); }}
.bubble .who.hue-3, .msg avatar.face.hue-3 {{ color: mix(@fg, #7cc779, 0.78); }}
.bubble .who.hue-4, .msg avatar.face.hue-4 {{ color: mix(@fg, #5fc2b8, 0.78); }}
.bubble .who.hue-5, .msg avatar.face.hue-5 {{ color: mix(@fg, #6aa8e8, 0.78); }}
.bubble .who.hue-6, .msg avatar.face.hue-6 {{ color: mix(@fg, #a68ae8, 0.78); }}
.bubble .who.hue-7, .msg avatar.face.hue-7 {{ color: mix(@fg, #e07fc4, 0.78); }}

/* message info: who got it and when */
.msginfo {{ min-width: 220px; padding: 4px 6px; }}
.msginfo .menu-heading {{ padding: 8px 0 2px; }}
.msginfo .menu-heading:first-child {{ padding-top: 2px; }}
.msginfo .info-row {{ padding: 3px 0; }}
.msginfo .info-row .when {{ color: alpha(@fg, {SECONDARY_ALPHA}); margin-left: 16px; font-size: {CAPTION}px; }}

/* where what you haven't read starts, as a chat opens */
.unread-line {{
  margin: 12px 0 8px; padding: 4px 0; font-size: {CAPTION}px; font-weight: 600;
  color: @accent; background-color: alpha(@accent, 0.10); border-radius: {PILL}px;
}}

/* an emoji offered for a typed ":word" */
.mentioning .suggested-emoji {{ font-size: {REACTION_EMOJI}px; }}
/* the emoji to answer with (reactions.py): over a message's menu, over the message from its
   React button, on the call card; sized to sit with a menu's lines ({BODY}px), not tower over them */
.reactions button.emoji {{ font-size: {REACTION_EMOJI}px; min-width: {REACTION_KEY}px; min-height: {REACTION_KEY}px;
  padding: 0; border-radius: {PILL}px; }}
.reactions button.more-emoji {{ font-size: {BODY + 2}px; min-width: {REACTION_KEY}px; min-height: {REACTION_KEY}px;
  padding: 0; border-radius: {PILL}px; color: @fg; }}
/* the foot of a conversation: "@" (where you're named) over the way back down */
.corner {{ margin: 0 0 12px; }}
.corner > * + * {{ margin-top: 8px; }}
/* both round, the same size and kind; "@" in the accent */
.corner button.jump-mention, button.to-latest {{
  margin: 0; min-width: 38px; min-height: 38px; border-radius: {PILL}px; padding: 0;
  background-color: mix(@bg, @fg, 0.16); border: 1px solid alpha(@fg, 0.10);
  box-shadow: 0 4px 14px alpha(black, 0.28);
}}
.corner button.jump-mention {{ color: @accent; font-weight: 700; font-size: 16px; }}
.corner button.jump-mention:hover {{ background-color: mix(@bg, @fg, 0.22); }}
button.to-latest {{
  background-color: mix(@bg, @fg, 0.16); color: @fg; border: 1px solid alpha(@fg, 0.10);
  box-shadow: 0 4px 14px alpha(black, 0.28);
}}
button.to-latest:hover {{ background-color: mix(@bg, @fg, 0.22); }}
button.to-latest .glyph {{ font-size: 22px; }}
button.to-latest .count {{ margin: -6px -8px 0 0; }}
/* marked unread: a dot, no number (font-size: its empty line would make it taller than wide) */
.chat .count.marked {{ min-width: 10px; min-height: 10px; padding: 0; font-size: 1px; }}

/* a conversation */
.thread-head {{ padding: 2px 4px 8px; }}
.thread-head avatar {{ margin: 0 10px 0 4px; }}
.messages {{ padding: 4px 2px 8px; }}
.day {{ font-size: {CAPTION}px; color: alpha(@fg, {TERTIARY_ALPHA}); margin: 10px 0 6px; }}
.msg {{ margin-top: 6px; }}
.msg.run {{ margin-top: 2px; }}  /* another from the same sender, right after */
/* your starred messages (starred.py) */
.starred-page {{ padding: 14px 18px 16px; }}
.starred-page > .title {{ font-weight: 600; margin: 0 6px 10px; }}
.starred-page list.found {{ border-radius: {CONTROL}px; background-color: alpha(@fg, {FILL}); }}
.starred-page list.found > row {{ padding: 8px 12px; border-radius: {CONTROL}px; }}
.starred-page list.found > row:hover {{ background-color: alpha(@fg, {HOVER}); }}
.starred-page .chatname {{ font-weight: 600; font-size: {SECONDARY}px; }}
.starred-page .when {{ font-size: {CAPTION}px; color: alpha(@fg, {TERTIARY_ALPHA}); }}
.starred-page .words {{ font-size: {SECONDARY}px; margin-top: 2px; }}
/* searching a conversation (find.py), above it */
.finding {{ margin: 6px 0 2px; }}
.finding .count-of {{ font-size: {CAPTION}px; color: alpha(@fg, {TERTIARY_ALPHA}); margin: 0 6px 0 10px; }}
.finding list.found {{ margin-top: 6px; border-radius: {CONTROL}px; background-color: alpha(@fg, {FILL}); }}
.finding list.found > row {{ padding: 6px 10px; border-radius: {CONTROL}px; }}
.finding list.found > row:hover {{ background-color: alpha(@fg, {HOVER}); }}
.finding .hit .when {{ font-size: {CAPTION}px; color: alpha(@fg, {TERTIARY_ALPHA}); min-width: 110px; margin-right: 10px; }}
.finding .hit .words {{ font-size: {SECONDARY}px; }}
/* a message gone to (found, or pinned): lit a moment */
.bubble.found {{ box-shadow: 0 0 0 2px alpha(@accent, 0.8); }}
/* what's pinned in the chat, above the conversation */
.pinned-bar {{ margin: 6px 0 2px; padding: 6px 12px; border-radius: {CONTROL}px; background-color: alpha(@fg, {FILL}); }}
.pinned-bar:hover {{ background-color: alpha(@fg, 0.1); }}
.pinned-bar .pinmark {{ font-size: 14px; min-width: 0; margin-right: 10px; color: @accent; }}
.pinned-bar .line {{ font-size: {SECONDARY}px; }}
.pinned-bar .count-of {{ font-size: {CAPTION}px; color: alpha(@fg, {TERTIARY_ALPHA}); margin-left: 10px; }}
.msg.notice {{ margin: 10px 0 4px; }}
.msg.typing .bubble {{ padding: 9px 12px; }}
.msg.typing loader {{ color: alpha(@fg, 0.55); }}
.notice-line {{ padding: 3px 12px; border-radius: {PILL}px; background-color: alpha(@fg, 0.05); }}
.notice-line .text {{ font-size: {CAPTION}px; color: alpha(@fg, {SECONDARY_ALPHA}); }}
/* answer it, react to it: beside the bubble while the pointer is on its row */
.msg .acts {{ opacity: 0; margin: 0 4px; transition: opacity {STATE_MS}ms ease; }}
.msg:hover .acts, .msg.held .acts {{ opacity: 1; }}  /* (held: its menu is open) */
.bubble {{ padding: 6px 10px 5px; border-radius: {INNER}px; background-color: alpha(@fg, {FILL}); }}
.bubble.mine {{ background-color: alpha(@accent, 0.30); }}
.bubble .who {{ font-size: {SECONDARY}px; font-weight: 600; color: alpha(@fg, {SECONDARY_ALPHA}); margin-bottom: 1px; }}
/* a group member's face, beside the first of their messages in a row (and room after it) */
.msg avatar.face {{ margin: 0 8px 0 0; }}
.msg .face-room {{ min-width: {FACE + 8}px; }}  /* (a face and its margin) */
.bubble .stamp {{ font-size: {CAPTION}px; color: alpha(@fg, {TERTIARY_ALPHA}); margin-left: 10px; }}
.bubble .stamp.read {{ color: @accent; }}
.bubble .text link {{ color: @accent; }}
.bubble .stamp.failed {{ color: @red; }}
.bubble .quote {{
  font-size: {SECONDARY}px; color: alpha(@fg, {SECONDARY_ALPHA}); padding: 3px 8px; margin: 1px 0 4px;
  border-left: 2px solid alpha(@fg, 0.3); border-radius: 2px;
}}
.bubble button.pill.code {{ margin: 6px 0 2px; }}
.bubble button.pill.code label {{ font-family: {FONT_MONO}; }}
/* a place's own map (no picture came with it): tiles over a quiet ground, a pin, the credit */
.bubble .map {{ background-color: alpha(@fg, {FILL}); }}
.bubble .card.place .map {{ border-radius: {CONTROL}px {CONTROL}px 0 0; }}  /* (as a picture that came with it is) */
.bubble .map .pin {{ font-size: 30px; color: @accent; margin-bottom: 26px; }}
.bubble .map .credit {{ font-size: 9px; color: alpha(black, 0.7); background-color: alpha(white, 0.65); padding: 0 4px; border-radius: 3px; margin: 3px; }}
.bubble .album-more {{ font-size: 26px; font-weight: 600; color: white; background-color: alpha(black, 0.45);
  border-radius: {CONTROL}px; }}  /* (over its photo exactly: the photo's corners) */  /* +N: an album's photos past four */
.bubble .reacts {{ margin: 4px 0 1px; }}
.bubble button.react {{
  min-height: 0; padding: 1px 7px; border-radius: {PILL}px; border: 1px solid transparent;
  background-color: alpha(@fg, {FILL}); transition: background-color {STATE_MS}ms ease, border-color {STATE_MS}ms ease;
}}
.bubble button.react label {{ font-size: {SECONDARY}px; color: alpha(@fg, 0.85); }}
.bubble button.react:hover {{ background-color: alpha(@fg, {HOVER}); }}
/* yours, as it is your own answer: tinted */
.bubble button.react.mine {{ background-color: alpha(@accent, 0.22); border-color: alpha(@accent, 0.55); }}
.bubble button.react.mine label {{ color: @fg; }}
/* a voice note: its button, and how far it has played */
.bubble button.play {{ min-width: 28px; min-height: 28px; margin-right: 8px; border-radius: {PILL}px; background-color: alpha(@fg, {FILL}); }}
.bubble button.play label {{ font-size: 15px; color: @fg; }}
.bubble played {{ margin-right: 10px; color: @fg; }}
.bubble .kind {{ font-size: 14px; min-width: 0; margin-right: 6px; color: alpha(@fg, 0.7); }}
.bubble.deleted .text, .bubble.deleted .kind {{ font-style: italic; color: alpha(@fg, {SECONDARY_ALPHA}); }}
.bubble.big {{ background-color: transparent; padding: 0 2px; }}  /* nothing but an emoji or three: */
.bubble.big .text {{ font-size: 44px; }}                               /* big, and no bubble behind */
.bubble picture {{ border-radius: {CONTROL}px; margin: 2px 0 4px; background-color: alpha(@fg, 0.06); }}
.bubble .shot {{ margin: 0 -6px 0; }}  /* a picture reaches nearly to the bubble's edges */
.bubble .album {{ margin: 0 -6px 0; }}  /* an album's grid does, its photos side by side */
.bubble .album .shot, .bubble .album picture {{ margin: 0; }}
.bubble.sticker {{ background-color: transparent; padding: 0; }}
.bubble.sticker picture {{ background-color: transparent; }}
/* over a sticker or big emoji: who said it and what it answers, in a small bubble of their own */
.bubble .lead {{ padding: 5px 10px 6px; margin-bottom: 4px; border-radius: {INNER}px; background-color: alpha(@fg, {FILL}); }}
.bubble.mine .lead {{ background-color: alpha(@accent, 0.30); }}
.bubble .lead .quote {{ margin-bottom: 0; }}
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
.composer button.icon {{ margin-left: 6px; min-width: 34px; min-height: 34px; }}
.composer button.icon.attach {{ margin: 0 6px 0 0; }}
/* a file waiting to be sent, above the field */
.attached {{ margin-top: 6px; padding: 6px 6px 6px 10px; border-radius: {CONTROL}px; background-color: alpha(@fg, {FILL}); }}
.attached picture {{ border-radius: {SMALL}px; margin-right: 10px; }}
.attached .kind {{ font-size: 16px; min-width: 0; margin-right: 10px; }}
.attached.recording .dot {{ color: @red; margin-right: 8px; }}
/* forwarding: where to (more.py) */
.forwarding {{ margin-top: 6px; padding: 8px; border-radius: {CONTROL}px; background-color: alpha(@fg, {FILL}); }}
.forwarding entry {{ margin: 6px 0 4px; }}
/* asking a poll (pollform.py), above the field */
.attached.polling {{ padding: 8px 10px 10px; }}
.polling .title {{ font-weight: 600; }}
.polling entry {{ margin-top: 6px; }}
.polling entry.question {{ font-weight: 600; }}
.polling .options entry {{ margin-top: 4px; }}
.polling .foot {{ margin-top: 10px; }}
.polling switch {{ margin-right: 10px; }}
/* a poll (poll.py): the bars and checks take the accent; the track and ring the text's color */
.poll {{ min-width: 270px; margin: 2px 0 0; }}
.poll .question {{ font-weight: 600; }}
.poll .asks {{ font-size: {CAPTION}px; color: alpha(@fg, {TERTIARY_ALPHA}); margin: 2px 0 6px; transition: color {STATE_MS}ms ease; }}
.poll .asks.warn {{ color: @orange; }}
.poll .option {{ padding: 6px 8px 8px; margin: 0 -8px; border-radius: {CONTROL}px; transition: background-color {STATE_MS}ms ease; }}
.poll .option:hover {{ background-color: alpha(@fg, {HOVER}); }}
.poll .option label.name {{ margin: 0 10px; }}
.poll .option .tally {{ font-size: {SECONDARY}px; color: alpha(@fg, {SECONDARY_ALPHA}); }}
.poll pollcheck, .poll pollbar {{ color: @accent; }}
.poll pollbar {{ margin: 7px 0 0 28px; }}
.bubble .total {{ font-size: {CAPTION}px; color: alpha(@fg, {TERTIARY_ALPHA}); margin: 4px 0 0; }}
/* a card in a bubble (cards.py): a link's preview, a place, a contact, a document */
.bubble .card {{ margin: 2px -4px 4px; padding: 8px; border-radius: {CONTROL}px; background-color: alpha(@fg, 0.06);
  transition: background-color {STATE_MS}ms ease; }}
.bubble.mine .card {{ background-color: alpha(@bg, 0.28); }}
.bubble .card.link:hover, .bubble .card.place:hover, .bubble .card.document:hover {{ background-color: alpha(@fg, 0.1); }}
.bubble .card .title {{ font-weight: 600; }}
.bubble .card .description {{ font-size: {SECONDARY}px; color: alpha(@fg, {SECONDARY_ALPHA}); }}
.bubble .card .site {{ font-size: {CAPTION}px; color: alpha(@fg, {TERTIARY_ALPHA}); margin-top: 2px; }}
.bubble .card.link picture {{ margin: 0 10px 0 0; border-radius: {SMALL}px; }}
.bubble .card.link.wide {{ padding: 0; }}
.bubble .card.link.wide picture {{ margin: 0; border-radius: {CONTROL}px {CONTROL}px 0 0; }}
.bubble .card.link.wide > box {{ padding: 8px 10px; }}
.bubble .card.place {{ padding: 0; }}
.bubble .card.place picture {{ margin: 0; border-radius: {CONTROL}px {CONTROL}px 0 0; }}
.bubble .card.place > box {{ padding: 8px 10px; }}
.bubble .card.document {{ padding: 8px 10px; min-width: 220px; }}
.bubble .card.document picture.page {{ margin: 0 12px 0 0; border-radius: 3px; background-color: white; }}
.bubble .card .glyph.doc {{ font-size: 26px; min-width: 0; margin: 0 10px 0 0; color: alpha(@fg, 0.75); }}
.bubble .card.contact {{ padding: 4px 8px; }}
.bubble .card.contact .person {{ padding: 4px 0; }}
.bubble .card.contact avatar {{ margin-right: 10px; }}
.bubble .card.contact button.pill {{ margin-left: 10px; }}
/* a group's members, offered as "@" is typed */
list.rows.mentioning {{ margin-top: 6px; padding: 4px; border-radius: {CONTROL}px; background-color: alpha(@fg, {FILL}); }}
list.rows.mentioning > row {{ padding: 5px 8px; }}
/* who is typing, above the field */
.about {{ font-size: {SECONDARY}px; color: alpha(@fg, {SECONDARY_ALPHA}); margin: 4px 4px 0; }}
.thread.dropping, .dropping {{ background-color: alpha(@fg, {HOVER}); border-radius: {INNER}px; }}
.composer button.icon > label {{ font-size: 19px; }}
.vacant {{ min-height: 160px; }}

/* the call card (call.py) */
.call .callhead {{ margin: 4px 4px 12px 6px; }}
.call .callhead avatar {{ margin-right: 12px; }}
.call button.glyphed label {{ font-family: {FONT_MONO}; font-size: 14px; }}
.call .callvideo {{ margin: 0 0 12px; border-radius: {CONTROL}px; background-color: black; }}
.call .callvideo .sub {{ color: alpha(white, 0.7); }}
.call .crowd {{ margin: -4px 6px 12px; }}
.call .crowd avatar.away {{ opacity: 0.45; }}
.call .callvideo .tile-name {{ margin: 6px 8px; font-size: {CAPTION}px; color: white;
  text-shadow: 0 1px 3px alpha(black, 0.8); }}
.call .tray {{ margin-top: 10px; }}
.call .tray entry.search-field {{ margin-bottom: 4px; }}
.floating .emoji {{ font-size: 34px; }}  /* (over the card, not in it: an overlay beside .call) */
.floating .sub {{ font-size: {CAPTION}px; }}
.call .callvideo picture.ours {{ margin: 8px; border-radius: {SMALL}px; border: 1px solid alpha(white, 0.5); }}
"""

LINK = re.compile(r"(https?://[^\s<>\"']+[^\s<>\"'.,;:!?)\]])")
# *bold* _italic_ ~struck~, as the chat apps write them: marks that hug their text
MARKS = (("*", "b"), ("_", "i"), ("~", "s"))
CODE = re.compile(r"(?<![\w`])`(?=\S)([^`\n]+?)(?<=\S)`(?![\w`])")  # `code`
BLOCK = re.compile(r"```(.+?)```", re.DOTALL)                        # ```a block, monospace```
QUOTE = re.compile(r"^&gt; ?", re.MULTILINE)                          # "> " starting a line (escaped)
BULLET = re.compile(r"^([*-]) (?=\S)", re.MULTILINE)                  # "- " or "* " starting a line
# the same after a link: only after a line break (the piece's own start isn't a line's)
QUOTE_AFTER = re.compile(r"(?<=\n)&gt; ?")
BULLET_AFTER = re.compile(r"(?<=\n)([*-]) (?=\S)")
MONO = '<span font_family="monospace" background="#80808033">'       # (a faint ground, either theme)
# a symbol that is text unless asked to be an emoji ("❤" is a plain outline; "❤️" the red heart)
TEXT_STYLE = re.compile(r"([\u00A9\u00AE\u203C\u2049\u2122\u2139\u2194-\u2199\u21A9\u21AA\u2300-\u23FF"
                        r"\u24C2\u25AA-\u25FE\u2600-\u27BF\u2934\u2935\u2B05-\u2B55\u3030\u303D\u3297\u3299])"
                        r"(?![\uFE0E\uFE0F\U0001F3FB-\U0001F3FF])")  # (nor before a skin tone: "✌🏽" is one)
EMOJI_ONLY = re.compile(
    r"^(?:[\U0001F000-\U0001FAFF\u2600-\u27BF\u2B00-\u2BFF\u200D\uFE0F\U0001F1E6-\U0001F1FF\U000E0020-\U000E007F]){1,12}$")


def emoji_style(text: str) -> str:
    """Each symbol that a font would draw as text asked to be an emoji: what a daemon gives
    as reactions comes without the asking, sometimes (Telegram's "❤")."""
    return TEXT_STYLE.sub("\\1\uFE0F", text)


def markup(text: str, mentions=()) -> str:
    """A message's text as Pango markup, as WhatsApp formats it: links clickable; the people
    it mentions ("@Alice", the names the daemon put in: `mentions`) set apart as links to
    "mention:<their index>"; *bold*, _italic_, ~struck~ and `code`; ```a block``` in
    monospace (nothing inside it is formatted); a line starting "> " as a quote, "- " or
    "* " as a bullet. Not inside a link or a name: an address keeps its underscores."""
    # the blocks first, kept apart from everything else
    pieces = BLOCK.split(text)
    out = []
    for i, piece in enumerate(pieces):
        if i % 2:
            out.append(f"{MONO}{GLib.markup_escape_text(piece.strip(chr(10)))}</span>")
        else:
            out.append(inline(piece, mentions))
    made = "".join(out)
    # marks that cross (*a _b* c_) nest wrongly: rather than lose the words, they go plain
    if not parses(made):
        made = inline(text, mentions, marks=False)
    return made


def plain(text: str) -> str:
    """A message's text on one line without its marks (*bold* as "bold"): a chat's last line
    in a list, where the marks would only show as typed. Links keep their underscores."""
    parts = LINK.split(BLOCK.sub(r"\1", text))
    for i, part in enumerate(parts):
        if i % 2 == 0:
            part = CODE.sub(r"\1", part)
            for mark, _tag in MARKS:
                m = re.escape(mark)
                part = re.sub(rf"(?<![\w{m}]){m}(?=\S)([^{m}\n]+?)(?<=\S){m}(?![\w{m}])", r"\1", part)
            parts[i] = part
    return " ".join("".join(parts).split())


def parses(made: str) -> bool:
    try:
        Pango.parse_markup(re.sub(r"</?a\b[^>]*>", "", made), -1, "\0")
        return True
    except GLib.Error:
        return False


def inline(text: str, mentions=(), marks: bool = True) -> str:
    # links found in the text as typed, each piece escaped on its own (an escaped "&quot;"
    # beside a link must not become part of it)
    parts = LINK.split(text)
    # each name once, the longest first ("@Alice K" before "@Alice"); a link to which it was
    index = {}
    for i, name in enumerate(mentions):
        if name:
            index.setdefault(GLib.markup_escape_text(name), i)
    names = sorted(index, key=len, reverse=True)
    named = re.compile("@(" + "|".join(map(re.escape, names)) + r")(?!\w)") if names else None
    for i, part in enumerate(parts):
        if i % 2:
            url = GLib.markup_escape_text(part)
            parts[i] = f'<a href="{url}">{url}</a>'
            continue
        part = GLib.markup_escape_text(part)
        if not marks:
            pieces = named.split(part) if named else [part]
            parts[i] = "".join(f'<a href="mention:{index[p]}"><span underline="none" weight="600">@{p}</span></a>'
                               if j % 2 else p for j, p in enumerate(pieces))
            continue
        quote, bullet = (QUOTE, BULLET) if i == 0 else (QUOTE_AFTER, BULLET_AFTER)
        part = quote.sub('<span alpha="45%">\u258e</span> ', part)
        part = bullet.sub("\u2022 ", part)
        pieces = named.split(part) if named else [part]
        for j, piece in enumerate(pieces):
            if j % 2:  # a name: a link (for the accent, and to open their chat)
                pieces[j] = (f'<a href="mention:{index[piece]}"><span underline="none" weight="600">'
                             f'@{piece}</span></a>')
                continue
            # `code` before the marks: what's inside it stays as typed
            codes = CODE.split(piece)
            for k, bit in enumerate(codes):
                if k % 2:
                    codes[k] = f"{MONO}\u2009{bit}\u2009</span>"
                    continue
                for mark, tag in MARKS:
                    m = re.escape(mark)
                    bit = re.sub(rf"(?<![\w{m}]){m}(?=\S)([^{m}\n]+?)(?<=\S){m}(?![\w{m}])", rf"<{tag}>\1</{tag}>", bit)
                codes[k] = bit
            pieces[j] = "".join(codes)
        parts[i] = "".join(pieces)
    return "".join(parts)


CODE_WORDS = re.compile(r"(?<!\w)(otp|code|passcode|password|verification|verify|one[- ]time|2fa|login|"
                        r"sign[- ]in)(?!\w)|(?<!\w)(?-i:PIN)(?!\w)", re.I)
# (not a number's part after its point or comma: 28.6129, 1,250)
CODE_DIGITS = re.compile(r"(?<![\w])(?<!\d[.,])(\d{3}[- ]\d{3}|\d{4,8})(?![\w])(?![.,]\d)")


def one_time_code(text: str) -> str | None:
    """A one-time code in a message ("Your OTP is 482913"), as the daemon finds one for its
    notification's Copy button: only where the words say it's a code; amounts and years aren't."""
    if not CODE_WORDS.search(text):
        return None
    for found in CODE_DIGITS.finditer(text):
        digits = re.sub(r"\D", "", found.group(1))
        before = text[max(0, found.start() - 5):found.start()].lower().rstrip()
        if before.endswith(("₹", "rs", "rs.", "inr", "$", "€", "£")):
            continue
        if len(digits) == 4 and digits.startswith(("19", "20")):
            continue
        return digits
    return None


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
