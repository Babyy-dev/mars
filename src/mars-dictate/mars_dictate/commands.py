"""Spoken punctuation and line breaks: "Hi Judy, new line, how are you" → "Hi Judy⏎How are you",
"eggs comma milk" → "eggs, milk".

The same words are also plain prose ("add a new line", "the trial period ended", "a comma
splice"), so a command has to look like one:
- not after an article, a possessive, a preposition or a verb that makes it a thing
  ("a new line", "my colon", "insert new line"), nor before a word that does ("comma
  separated", "period of time");
- "period" only where a sentence ends: last, or before punctuation or a capital.
The recognizer puts its own punctuation around a word said apart ("eggs, comma milk"); a
command takes it in, so nothing comes out twice. A line break drops the comma before it
(the pause put it there) and keeps a full stop. Say "comma, new line" for both.
The cases are in tests/commands.txt (`mars-dictate cases`).
"""
import re

SYMBOLS = {
    "new line": "\n", "next line": "\n", "new paragraph": "\n\n",
    "comma": ",", "full stop": ".", "period": ".", "question mark": "?",
    "exclamation mark": "!", "exclamation point": "!", "colon": ":", "semicolon": ";",
    "semi colon": ";", "semi-colon": ";",
}
# Words before a command word that make it prose
NOT_AFTER = set("""a an the this that these those each every any another one no some same
my your his her our their its whose which what of on in at to with without per for by from
add adds adding added insert inserting inserted put puts putting start starting need needs
want wants use using type typing press pressing hit enter remove removing delete deleting
missing extra trailing blank empty single double new""".split())
# ... and words after it
NOT_BEFORE = set("""of character characters splice splices key keys button symbol sign
separated delimited break breaks cancer""".split())

_PHRASES = sorted(SYMBOLS, key=len, reverse=True)
COMMAND = re.compile(
    r"(?P<pre>[,;:.?!])?(?P<sp>\s*)(?<![\w'-])(?P<cmd>" + "|".join(re.escape(p).replace(r"\ ", r"[\s-]+") for p in _PHRASES)
    + r")(?![\w'-])(?P<post>[,;:.?!])?", re.I)
CAP = "\x01"  # marks where the next letter starts a sentence or line


def _word_before(text, end):
    m = re.search(r"([\w'-]+)\W*$", text[:end])
    return m.group(1).lower() if m else ""


def _word_after(text, start):
    m = re.match(r"\W*?([\w'-]+)", text[start:])
    return m.group(1) if m else ""


def apply(text):
    """text with the spoken commands in it turned into what they say."""
    if not COMMAND.search(text):
        return text

    def one(m):
        phrase = re.sub(r"[\s-]+", " ", m.group("cmd").lower())
        symbol = SYMBOLS.get(phrase) or SYMBOLS[phrase.replace(" ", "")]
        before, after = _word_before(text, m.start("cmd")), _word_after(text, m.end("cmd"))
        if before in NOT_AFTER or after.lower() in NOT_BEFORE:
            return m.group(0)
        if phrase == "period" and after and not m.group("post") and not after[0].isupper():
            return m.group(0)  # "the trial period ended"
        pre = m.group("pre") or ""
        if symbol.startswith("\n"):
            return (pre if pre in ".?!" else "") + symbol + CAP
        return symbol + (CAP if symbol in ".?!" else "") + " "

    out = COMMAND.sub(one, text)
    out = re.sub(CAP + r"(\s*)(\w)", lambda m: m.group(1) + m.group(2).upper(), out).replace(CAP, "")
    out = re.sub(r"[ \t]+([,;:.?!])", r"\1", out)  # "eggs ," → "eggs,"
    out = re.sub(r"[ \t]*\n[ \t]*", "\n", out)
    out = re.sub(r"[ \t]{2,}", " ", out)
    return out.strip(" \t")
