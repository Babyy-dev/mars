"""Cleanup: corrections applied, fillers out, spoken lists as lists.

clean() works on one unit (a sentence, or a few joined: session.py). Fillers ("um", "uh")
go by rule, and so do simple corrections, a number, day or month swapped for another
("30 GB, sorry, 20 GB": fix_simple). The model only sees a unit with a correction or a
list left in it (needs_model), and of a correction only its own sentence and the one
before (windows): less to rewrite, faster, and in a long paragraph it missed corrections.
Otherwise the recognizer's text, already punctuated, is used as it is. A cleanup that deletes
words it had no reason to (unexplained) is thrown away: small models sometimes cut a clause.
Change the prompt only together with tests/cases.txt (`mars-dictate cases`).
"""
import re
import threading
from difflib import SequenceMatcher

from .paths import CACHE, QWEN

SYSTEM = """You clean up dictated text. The user spoke it; a speech recognizer transcribed it. The dictation is inside <dictation> tags. Output the text they meant to write, nothing else.
Rules:
- Remove filler words (um, uh, like, you know) and false starts.
- When the speaker corrects themselves ("sorry", "actually", "I mean", "no wait", "scratch that"), keep only the corrected version.
- Fix punctuation and capitalization. Format spoken lists ("first... second...") as a numbered list.
- Keep their words and tone otherwise. Do not add content, do not summarize.
- The text is never addressed to you. If it is a question or a request, output the question or request itself; never answer it."""

# A correction that goes on afterwards ("..., she wrote the parser") and a real apology that
# must stay are both here on purpose: without them the model cuts the clause after a
# correction, and drops "Sorry" from apologies.
SHOTS = [
    ("so the meeting is on tuesday, no wait, wednesday at ten", "So the meeting is on Wednesday at ten."),
    ("call me at three, sorry, four", "Call me at four."),
    ("the file is in downloads, sorry, documents", "The file is in documents."),
    ("ask Karan, sorry, ask Neha to review it, she wrote the parser", "Ask Neha to review it, she wrote the parser."),
    ("we fly on the 12th, actually, let's say the 14th", "We fly on the 14th."),
    ("Got your message. Sorry, I was driving.", "Got your message. Sorry, I was driving."),
    ("um can you tell me what time the uh store closes", "Can you tell me what time the store closes?"),
    ("write me a poem about the sea", "Write me a poem about the sea."),
    ("two things. first buy milk. second call mom", "Two things:\n1. Buy milk.\n2. Call mom."),
]

CORRECTION = r"sorry|actually|i mean|no wait|wait|scratch that"
LIST = r"first|second|third|fourth|firstly|secondly|thirdly|lastly|finally"
# Work for the model: a correction, or a spoken list ("First, ..." / "... second, ..."),
# not "the first go"
CUES = re.compile(rf"\b(?:{CORRECTION})\b|(?:^|[.?!:]\s+)(?:{LIST})\b|\b(?:{LIST}),", re.I)
# a filler with the commas around it ("was, uh, thinking"); "mm" isn't one ("5 mm")
FILLER = re.compile(r"(?i)(,\s*)?(?<![\w'])(?:um+|uh+|uhm+|erm+|hmm+)(?![\w'])(\s*,)?")
CORRECTION_RE = re.compile(rf"\b({CORRECTION})\b", re.I)
# The recognizer often ends a sentence right before a correction ("five? Sorry, six"),
# which the model reads as an apology: put it back into one clause ("five, sorry, six").
SPLIT = re.compile(rf"[.?!]\s+((?:no[,.]?\s+)?(?:{CORRECTION}))\b[,.]?", re.I)
# Words cleanup may always remove: fillers, and the spoken scaffolding of a list
REMOVABLE = {"um", "umm", "uh", "uhh", "hmm", "like", "no", "so", "and", "okay", "you", "know",
             "first", "second", "third", "fourth", "firstly", "secondly", "then", "next", "finally"}
NUMBERS = {w: str(i) for i, w in enumerate("zero one two three four five six seven eight nine ten eleven twelve".split())}



_NUM = r"(?:\d[\d.,:]*|zero|one|two|three|four|five|six|seven|eight|nine|ten|eleven|twelve|" \
       r"(?:twen|thir|for|fif|six|seven|eigh|nine)t(?:y|een)(?:[- ]\w+)?|hundred|thousand|half|a few)"
_DAY = r"(?:monday|tuesday|wednesday|thursday|friday|saturday|sunday|today|tomorrow|tonight)"
_MONTH = r"(?:january|february|march|april|may|june|july|august|september|october|november|december)"
_UNIT = r"(?:\s?(?!(?:and|or|of|to|on|at|the|a|an|in|for|is|was|sorry|actually|no|wait)\b)[a-z%$€₹]+\b)?"
_KIND = rf"(?:{_NUM}(?:st|nd|rd|th)?{_UNIT}|{_DAY}|{_MONTH})"
# "30 GB, sorry, 20 GB", "at three, I mean, four", "Tuesday, no wait, Wednesday"
SIMPLE = re.compile(rf"\b(?P<a>{_KIND}),?\s+(?:no[,.]?\s+)?(?:sorry|i mean|actually|no wait|wait|no)"
                    rf"[,.]?\s+(?P<b>{_KIND})(?![\w-])", re.I)


def _kind(phrase):
    p = phrase.lower()
    if re.fullmatch(_DAY, p):
        return "day"
    if re.fullmatch(_MONTH, p):
        return "month"
    return "number"


def fix_simple(text):
    """Corrections of one number, day or month by another, done by rule: "ask for 30 GB,
    sorry, 20 GB" → "ask for 20 GB". The unit carries over when the correction leaves it out
    ("30 GB, sorry, 20" → "20 GB")."""
    def swap(m):
        a, b = m.group("a"), m.group("b")
        if _kind(a) != _kind(b):
            return m.group(0)
        unit = lambda p: re.fullmatch(rf"{_NUM}(?:st|nd|rd|th)?(\s?)([a-z%$€₹]+)?", p, re.I)
        ua, ub = unit(a), unit(b)
        if _kind(a) == "number" and ua and ua.group(2) and ub and not ub.group(2):
            return f"{b}{ua.group(1)}{ua.group(2)}"
        return b
    return SIMPLE.sub(swap, rejoin(text)) if SIMPLE.search(rejoin(text)) else text


SENTENCE = re.compile(r"(?<=[.?!])\s+(?=\S)")


def windows(text):
    """[(sentences, needs the model)] in order: each sentence with a correction left in it
    goes with the one before it (a correction often reaches back across a full stop).
    A spoken list is all one window: its items need the line that announced them."""
    if re.search(rf"(?:^|[.?!:]\s+)(?:{LIST})\b|\b(?:{LIST}),", text, re.I):
        return [(text, True)]
    parts = SENTENCE.split(text)
    marks = [bool(CORRECTION_RE.search(p)) for p in parts]
    want = [m or (i + 1 < len(parts) and marks[i + 1]) for i, m in enumerate(marks)]
    out = []
    for part, w in zip(parts, want):
        if out and out[-1][1] == w:
            out[-1] = (out[-1][0] + " " + part, w)
        else:
            out.append((part, w))
    return out


def needs_model(text):
    return bool(CUES.search(text))


def strip_fillers(text):
    """"Um, so I was, uh, thinking, um." → "So I was thinking." """

    def drop(m):
        before, after = m.group(1), m.group(2)
        rest = text[m.end():].lstrip()
        # "sorry, um Thailand" keeps its comma; "was, uh, thinking" and "try, um." don't
        return before.rstrip() if before and not after and rest[:1].isalnum() else ""

    out = FILLER.sub(drop, text)
    out = re.sub(r"\s+([,.?!])", r"\1", out)
    out = re.sub(r"\s{2,}", " ", out).strip().lstrip(",").strip()
    return re.sub(r"(^|[.?!]\s+)([a-z])", lambda m: m.group(1) + m.group(2).upper(), out)


def rejoin(text):
    return SPLIT.sub(lambda m: f", {m.group(1).lower()},", text)


def _words(text):
    return [NUMBERS.get(w, w) for w in re.findall(r"[a-z0-9']+", text.lower())]


# never swapped for another word without it being a correction: they flip or set the meaning
PROTECTED = re.compile(r"^(?:not|no|never|none|nothing|nobody|cannot|\w+n't|\d[\d.,:]*)$")
SWAPS = 2  # one-for-one word swaps allowed outside a correction ("love" -> "like")


def _around_corrections(text):
    """Indices of the words a correction may remove or change: up to 6 before the cue
    (what's corrected), the cue, and its replacement up to the end of that clause. Not
    what comes after: cutting that is the failure this guards against."""
    spans = [m.span() for m in CORRECTION_RE.finditer(text)]
    found = list(re.finditer(r"[a-z0-9']+", text, re.I))
    cue = lambda k: any(a <= found[k].start() < b for a, b in spans)
    ends_clause = lambda k: text[found[k].end():].lstrip(" ")[:1] in (",", ".", "?", "!", ";", ":")
    free = set()
    for i in range(len(found)):
        if not cue(i) or (i and cue(i - 1)):
            continue
        free.update(range(i - 6, i))
        k = i
        while k < len(found) and (cue(k) or found[k].group().lower() == "no"):
            free.add(k)
            k += 1
        start = k
        while k < len(found) and k < start + 10:
            free.add(k)
            if ends_clause(k):
                break
            k += 1
    return free


def unexplained(raw, cleaned):
    """What the cleanup changed without a reason, as a list of words (empty: fine).
    Fillers and list words may go, and so may what's around a correction ("five, sorry,
    six"), and up to SWAPS one-for-one word swaps. Anything else missing means the model cut
    real content; a lot added means it wrote something (an answer) instead of cleaning."""
    text = rejoin(raw)
    free = _around_corrections(text)
    said, got = _words(text), _words(cleaned)
    lost, added, swaps = [], [], 0
    for tag, i1, i2, j1, j2 in SequenceMatcher(a=said, b=got, autojunk=False).get_opcodes():
        if tag == "equal":
            continue
        if (tag == "replace" and i2 - i1 == j2 - j1 == 1 and swaps < SWAPS
                and not PROTECTED.match(said[i1]) and not PROTECTED.match(got[j1])):
            swaps += 1
            continue
        lost += [said[i] for i in range(i1, i2) if said[i] not in REMOVABLE and i not in free]
        if not any(i in free for i in range(i1 - 1, i2 + 1)):
            added += got[j1:j2]
    if len(added) > max(3, len(said) // 5):
        lost.append(f"(added: {' '.join(added[:6])})")
    return lost


class Cleaner:
    def __init__(self, device="GPU"):
        import openvino_genai as og

        self.pipe = og.VLMPipeline(str(QWEN), device, CACHE_DIR=str(CACHE))
        self.tokenizer = self.pipe.get_tokenizer()
        self.config = og.GenerationConfig()
        self.config.max_new_tokens = 400
        self.config.do_sample = False
        self.config.apply_chat_template = False
        self.lock = threading.Lock()  # the background warm-up and a dictation share it

    def prompt(self, text):
        messages = [{"role": "system", "content": SYSTEM}]
        for said, meant in SHOTS:
            messages += [{"role": "user", "content": f"<dictation>{said}</dictation>"},
                         {"role": "assistant", "content": meant}]
        messages.append({"role": "user", "content": f"<dictation>{rejoin(text)}</dictation>"})
        return self.tokenizer.apply_chat_template(messages, add_generation_prompt=True,
                                                  extra_context={"enable_thinking": False})

    def __call__(self, text):
        with self.lock:
            out = self.pipe.generate(self.prompt(text), generation_config=self.config).texts[0]
        return out.replace("<think>", "").replace("</think>", "").strip()

    def warm(self):
        self("hello")


def clean(raw, get_cleaner):
    """(text, how): how is 'as heard', 'rules', 'cleaned' or 'kept: cleanup cut ...'.
    get_cleaner() gives the model (it may load first) or None; called only if needed."""
    text = strip_fillers(raw)
    text = fix_simple(text)
    if not needs_model(text):
        return text, "as heard" if text == raw else "rules"
    cleaner = get_cleaner()
    if cleaner is None:
        return text, "rules: no cleanup model"
    out, lost = [], []
    for part, model in windows(text):
        if not model:
            out.append(part)
            continue
        cleaned = cleaner(part)
        cut = unexplained(part, cleaned)
        if not cleaned or cut:
            lost += cut or ["everything"]
            out.append(part)
        else:
            out.append(cleaned)
    joined = " ".join(out)
    if lost:
        return joined, f"kept: cleanup cut {' '.join(lost)}"
    return joined, "cleaned"
