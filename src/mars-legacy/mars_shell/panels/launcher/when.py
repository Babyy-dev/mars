"""Reading a time out of words, and saying it back. No GTK.

A query is a timer or a reminder when it holds a length or a time, in any order, with
whatever else it says becoming the label:

  tea 10m, 10 min tea, timer 25         a length (a bare number after "timer" is minutes);
  in 1h30 stretch, 1 hour 30 min        lengths add up
  call judy at 5, 5pm call judy         a time: without am/pm, the next 5 o'clock to come
  tomorrow 9am dentist, friday 3pm      a day (today, tonight, tomorrow, a weekday) and
  remind me tomorrow morning to ...     a part of one (morning 9, afternoon 14, evening 18,
                                        tonight 20) when no time is said

Nothing is guessed silently: the row says the day and time it read ("Today at 17:00 ·
in 3 h 18 min") before Enter does anything.
"""

import re
import time
from dataclasses import dataclass
from datetime import datetime, timedelta

UNITS = {"s": 1, "sec": 1, "secs": 1, "second": 1, "seconds": 1,
         "m": 60, "min": 60, "mins": 60, "minute": 60, "minutes": 60,
         "h": 3600, "hr": 3600, "hrs": 3600, "hour": 3600, "hours": 3600,
         "d": 86400, "day": 86400, "days": 86400}
COMPACT = re.compile(r"^(\d+(?:\.\d+)?)([a-z]+)$")   # 10m, 1.5h, 90s
HOURS_MINUTES = re.compile(r"^(\d+)h(\d+)m?$")       # 1h30
NUMBER = re.compile(r"^\d+(?:\.\d+)?$")
CLOCK = re.compile(r"^(\d{1,2})(?:[:.](\d{2}))?(am|pm|a|p)?$")
WORD_NUMBERS = {"a": 1, "an": 1, "one": 1, "half": 0.5, "quarter": 0.25}

# trigger word -> what it makes
TRIGGERS = {"timer": "timer", "timers": "timer", "countdown": "timer",
            "remind": "reminder", "reminder": "reminder", "alarm": "alarm", "wake": "alarm"}
AFTER_TRIGGER = {"me", "up"}          # remind me, wake me up
DAYS = {"today": 0, "tonight": 0, "tomorrow": 1, "tmrw": 1, "tmr": 1}
WEEKDAYS = ["monday", "tuesday", "wednesday", "thursday", "friday", "saturday", "sunday"]
PARTS = {"morning": 9, "afternoon": 14, "evening": 18, "tonight": 20, "night": 20}  # o'clock
PM_PARTS = {"afternoon", "evening", "tonight", "night"}
NAMED = {"noon": (12, 0), "midday": (12, 0), "midnight": (0, 0)}
BEFORE_LENGTH = {"in", "for", "after"}
BEFORE_TIME = {"at", "by", "on", "this", "next"}
# words that join the label to the rest, dropped at its ends ("remind me TO call mom AT")
GLUE = {"to", "about", "that", "for", "at", "in", "on", "and", "a", "an", "set", "the", "me"}
EARLY = 7           # "at 5" with a day but no am/pm: before this hour means the afternoon
FURTHEST = 366 * 86400


@dataclass
class When:
    due: float          # epoch seconds
    kind: str           # "timer" (a length) or "reminder" / "alarm" (a time)
    label: str          # what's left, as typed ("Call Judy"), maybe ""
    length: float = 0   # a timer's length, seconds
    asked: bool = False  # a trigger word was typed ("timer", "remind")


def read(text: str, now: float | None = None) -> When | None:
    """The timer or reminder a query asks for, or None."""
    now = time.time() if now is None else now
    raw = text.split()
    words = [w.lower().strip(",.!?") for w in raw]
    used = [False] * len(words)
    trigger = None
    length = 0.0
    clock = day = weekday = part = None
    i = 0
    while i < len(words):
        w = words[i]
        if w in TRIGGERS and trigger is None:
            trigger = TRIGGERS[w]
            used[i] = True
            while i + 1 < len(words) and words[i + 1] in AFTER_TRIGGER:
                i += 1
                used[i] = True
        elif (n := read_length(words, i)) is not None:
            secs, taken = n
            length += secs
            for k in range(i, i + taken):
                used[k] = True
            if i and words[i - 1] in BEFORE_LENGTH:
                used[i - 1] = True
            i += taken - 1
        elif (c := read_clock(words, i)) is not None:
            clock, taken = c
            for k in range(i, i + taken):
                used[k] = True
            if i and words[i - 1] in BEFORE_TIME:
                used[i - 1] = True
            i += taken - 1
        elif w in DAYS or w in WEEKDAYS:
            if w in DAYS:
                day = DAYS[w]
            else:
                weekday = WEEKDAYS.index(w)
            if w == "tonight":
                part = w
            used[i] = True
            if i and words[i - 1] in BEFORE_TIME:
                used[i - 1] = True
        elif w in PARTS and (day is not None or weekday is not None or trigger
                             or any(x in DAYS or x in WEEKDAYS for x in words)):
            part = w
            used[i] = True
            if i and words[i - 1] == "this":
                used[i - 1] = True
        i += 1

    # "timer 25": a bare number after "timer" is minutes
    if trigger == "timer" and not length and clock is None:
        for k, w in enumerate(words):
            if not used[k] and NUMBER.match(w):
                length, used[k] = float(w) * 60, True
                break
    # "alarm 7": a bare number after "alarm" is the hour it rings, as if after "at"
    if trigger == "alarm" and not length and clock is None:
        for k, w in enumerate(words):
            if not used[k] and (c := read_clock(["at", w], 1)) is not None:
                clock, used[k] = c[0], True
                break

    timed = clock is not None or day is not None or weekday is not None or part is not None
    if length and timed:
        return None  # "in 10 min at 5": which?
    if length:
        due = now + length
        kind = trigger if trigger in ("reminder", "alarm") else "timer"  # ("alarm in 10 min": an Alarm)
    elif timed and (clock is not None or trigger):
        due = due_at(now, clock, day, weekday, part, waking=trigger == "alarm")
        if due is None:
            return None
        kind = trigger if trigger in ("reminder", "alarm") else "reminder"
    else:
        return None
    if not now < due <= now + FURTHEST:
        return None
    return When(due=due, kind=kind, label=label(raw, used), length=length, asked=bool(trigger))


def read_length(words: list[str], i: int) -> tuple[float, int] | None:
    """A length at words[i]: (seconds, words it took)."""
    w = words[i]
    nxt = words[i + 1] if i + 1 < len(words) else ""
    if m := HOURS_MINUTES.match(w):
        return int(m.group(1)) * 3600 + int(m.group(2)) * 60, 1
    if (m := COMPACT.match(w)) and m.group(2) in UNITS:
        return float(m.group(1)) * UNITS[m.group(2)], 1
    if NUMBER.match(w) and nxt in UNITS:
        return float(w) * UNITS[nxt], 2
    if w in WORD_NUMBERS:
        # "an hour", "half an hour", "half hour", "a quarter of an hour"
        k, n = i + 1, WORD_NUMBERS[w]
        while k < len(words) and words[k] in ("a", "an", "of", "quarter"):
            if words[k] == "quarter":
                n *= 0.25
            k += 1
        if k < len(words) and words[k] in UNITS and len(words[k]) > 1:
            return n * UNITS[words[k]], k - i + 1
    return None


def read_clock(words: list[str], i: int) -> tuple[tuple[int, int, str | None], int] | None:
    """A time of day at words[i]: ((hour, minute, "am"/"pm"/None), words it took). A bare
    number counts only after "at" ("at 5"), so "brightness 40" stays a number."""
    w = words[i]
    if w in NAMED:
        h, m = NAMED[w]
        return (h, m, "24h"), 1
    match = CLOCK.match(w)
    if not match:
        return None
    hour, minute, half = int(match.group(1)), int(match.group(2) or 0), match.group(3)
    taken = 1
    nxt = words[i + 1] if i + 1 < len(words) else ""
    if not half and nxt in ("am", "pm", "a.m.", "p.m."):
        half, taken = nxt, 2
    if not half and not match.group(2) and not (i and words[i - 1] in ("at", "by")):
        return None
    if hour > 23 or minute > 59 or (half and not 1 <= hour <= 12):
        return None
    half = {"a": "am", "a.m.": "am", "p": "pm", "p.m.": "pm"}.get(half, half)
    if half is None and (hour >= 13 or match.group(1).startswith("0")):
        half = "24h"  # 17:30, 09:00: a 24-hour time
    return (hour, minute, half), taken


def due_at(now: float, clock, day, weekday, part, waking: bool = False) -> float | None:
    """When a time (and maybe a day, or a part of one) next comes. waking: an alarm, so
    "7" is the morning."""
    today = datetime.fromtimestamp(now).replace(hour=0, minute=0, second=0, microsecond=0)
    if clock is None:
        hour, minute, half = PARTS.get(part, 9), 0, "24h"
    else:
        hour, minute, half = clock

    def hours():
        """The hours "5" could mean, likelier first."""
        if half == "24h":
            return [hour]
        if half in ("am", "pm"):
            return [hour % 12 + (12 if half == "pm" else 0)]
        if part:
            return [hour % 12 + (12 if part in PM_PARTS else 0)]
        if hour == 12:  # noon ("12am" is midnight)
            return [12]
        if waking:
            return [hour % 12]
        if hour < EARLY:  # "at 5" is the afternoon (an alarm, or "5am", says otherwise)
            return [hour % 12 + 12]
        if weekday is not None or day:  # a day ahead: "at 9" is its morning
            return [hour % 12]
        return [hour % 12, hour % 12 + 12]  # today: whichever comes next

    if weekday is not None:
        days = [(weekday - today.weekday()) % 7]
        days.append(days[0] + 7)
    elif day is not None:
        days = [day]
    else:
        days = [0, 1]
    for d in days:
        for h in sorted(hours()):
            t = (today + timedelta(days=d, hours=h, minutes=minute)).timestamp()
            if t > now:
                return t
    return None


def label(raw: list[str], used: list[bool]) -> str:
    left = [w.strip(",.!?") for w, u in zip(raw, used) if not u]
    while left and left[0].lower() in GLUE:
        left.pop(0)
    while left and left[-1].lower() in GLUE:
        left.pop()
    text = " ".join(left)
    return text[:1].upper() + text[1:]


# ── saying it back ──

def length_text(secs: float) -> str:
    """10 min, 1 h 30 min, 45 s, 2 d 3 h."""
    secs = int(round(secs))
    if secs < 60:
        return f"{secs} s"
    if secs < 3600 and secs % 60:
        return f"{secs // 60} min {secs % 60} s" if secs < 600 else f"{round(secs / 60)} min"
    mins = round(secs / 60)
    d, rest = divmod(mins, 1440)
    h, m = divmod(rest, 60)
    parts = [f"{d} d"] * bool(d) + [f"{h} h"] * bool(h) + [f"{m} min"] * bool(m and not d)
    return " ".join(parts) or "0 min"


def left_text(secs: float) -> str:
    """A countdown, rounded up: 7 min, 45 s."""
    return length_text(secs if secs < 60 else (secs // 60 + (secs % 60 > 0)) * 60)


def day_text(t: float, now: float | None = None) -> str:
    """Today at 17:00, Tomorrow at 09:00, Friday at 15:00, Fri 21 Nov at 15:00."""
    now = time.time() if now is None else now
    then, today = datetime.fromtimestamp(t), datetime.fromtimestamp(now).date()
    days = (then.date() - today).days
    clock = then.strftime("%H:%M")
    if days == 0:
        return f"Today at {clock}"
    if days == 1:
        return f"Tomorrow at {clock}"
    if days < 7:
        return f"{then.strftime('%A')} at {clock}"
    return f"{then.strftime('%a %-d %b')} at {clock}"
