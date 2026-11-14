"""The calendars the calendar panel shows: Google's (or any) read through their secret iCal
links, read-only. No GTK.

~/.config/mars/calendars lists them, one per line: the link, the color its events take
(accent, purple, green, orange, yellow, teal, red), its name; a line starting with "#" is a
comment. The panel's Calendars page writes it (add, remove); it's this machine's own, 0600
and out of the repo: a secret link reads the calendar without signing in, so it's a password.

gather() runs on a thread: it downloads each link (when asked; the panel asks at most
every REFRESH_S while it's open) into ~/.cache/mars/calendars/, so the panel opens with
what it had and works offline, then expands the events for a window around today:
repeats, moved and cancelled occurrences, declined invitations dropped. Only those
occurrences are kept, not the parsed calendars.
"""

import datetime as dt
import hashlib
import os
import re
import sys
import urllib.request
from pathlib import Path
from typing import NamedTuple

CONFIG = Path(os.environ.get("XDG_CONFIG_HOME", Path.home() / ".config")) / "mars" / "calendars"
CACHE = Path(os.environ.get("XDG_CACHE_HOME", Path.home() / ".cache")) / "mars" / "calendars"
COLORS = ("accent", "purple", "green", "orange", "yellow", "teal", "red")
REFRESH_S = 10 * 60
TIMEOUT_S = 20
BACK_MONTHS, AHEAD_DAYS = 2, 400   # the window expanded around today

# a meeting's link, wherever the invitation put it
MEETING = re.compile(
    r"https://(?:[\w-]+\.)?zoom\.us/(?:j|my|w|s)/[^\s<>\"'\\]+"
    r"|https://meet\.google\.com/[a-z]{3}-[a-z]{4}-[a-z]{3}"
    r"|https://teams\.microsoft\.com/l/meetup-join/[^\s<>\"'\\]+")


class Calendar(NamedTuple):
    url: str
    color: str
    name: str

    @property
    def where(self) -> str:
        """Whose calendar it is: Google, Outlook, iCloud, or the site's name."""
        host = re.sub(r"^\w+://([^/]+).*", r"\1", self.url).lower()
        for part, name in (("google", "Google"), ("outlook", "Outlook"), ("office", "Outlook"),
                           ("icloud", "iCloud"), ("fastmail", "Fastmail")):
            if part in host:
                return name
        return host.removeprefix("www.")


class Event(NamedTuple):
    start: dt.datetime  # local, aware; an all-day event's is its first day's midnight
    end: dt.datetime
    all_day: bool
    title: str
    color: str          # a role from COLORS
    link: str           # a meeting to join, or ""

    @property
    def key(self) -> str:
        return f"{self.start.timestamp()}|{self.title}"


def configured() -> list[Calendar]:
    """The calendars in CONFIG, in its order."""
    out = []
    try:
        lines = CONFIG.read_text().splitlines()
    except OSError:
        return out
    for line in lines:
        words = line.split()
        if not words or words[0].startswith("#"):
            continue
        url = re.sub(r"^webcal://", "https://", words[0])
        rest = words[1:]
        color = rest.pop(0) if rest and rest[0] in COLORS else COLORS[len(out) % len(COLORS)]
        out.append(Calendar(url, color, " ".join(rest)))
    return out


def save(calendars: list[Calendar]) -> None:
    CONFIG.parent.mkdir(parents=True, exist_ok=True)
    tmp = CONFIG.with_suffix(".tmp")
    fd = os.open(tmp, os.O_WRONLY | os.O_CREAT | os.O_TRUNC, 0o600)
    with os.fdopen(fd, "w") as f:
        f.write("# the calendar panel's calendars: link, color, name (its Calendars page writes this)\n")
        f.writelines(f"{c.url} {c.color} {c.name}".rstrip() + "\n" for c in calendars)
    os.replace(tmp, CONFIG)


def link(text: str) -> str | None:
    """text as a calendar link, if it reads as one."""
    text = text.strip()
    if re.fullmatch(r"(https?|webcal)://\S+", text):
        return re.sub(r"^webcal://", "https://", text)
    return None


def add(url: str) -> Calendar:
    """Download a calendar and keep it, in the next color not taken. Raises ValueError
    (with what to say) if it can't be had. On a thread: it waits on the network."""
    have = configured()
    if any(c.url == url for c in have):
        raise ValueError("Already added")
    try:
        download(url)
    except ValueError:
        raise ValueError("That link isn't a calendar")
    except Exception:
        raise ValueError("Couldn't open that link")
    head = cached(url).read_bytes()[:65536].decode("utf-8", "replace")
    name = m.group(1).strip() if (m := re.search(r"^X-WR-CALNAME:(.*)$", head, re.M)) else ""
    taken = [c.color for c in have]
    color = min(COLORS, key=lambda c: (taken.count(c), COLORS.index(c)))
    cal = Calendar(url, color, name.replace("\\,", ",") or "Calendar")
    save(have + [cal])
    return cal


def remove(url: str) -> None:
    save([c for c in configured() if c.url != url])
    cached(url).unlink(missing_ok=True)


def cached(url: str) -> Path:
    return CACHE / (hashlib.sha256(url.encode()).hexdigest()[:24] + ".ics")


def download(url: str) -> None:
    """Fetch a calendar into the cache (kept as it was if this fails)."""
    req = urllib.request.Request(url, headers={"User-Agent": "mars-shell"})
    with urllib.request.urlopen(req, timeout=TIMEOUT_S) as r:
        data = r.read()
    if b"BEGIN:VCALENDAR" not in data[:4096]:
        raise ValueError("not a calendar")
    CACHE.mkdir(parents=True, exist_ok=True, mode=0o700)
    path = cached(url)
    tmp = path.with_suffix(".tmp")
    fd = os.open(tmp, os.O_WRONLY | os.O_CREAT | os.O_TRUNC, 0o600)
    with os.fdopen(fd, "wb") as f:
        f.write(data)
    os.replace(tmp, path)


def gather(fetch: bool) -> dict[dt.date, list[Event]]:
    """Every configured calendar's events in the window, by the days they cover, all-day
    ones first then by start. fetch: download them first."""
    days: dict[dt.date, list[Event]] = {}
    calendars = configured()
    if not calendars:
        return days
    try:
        import icalendar
        import recurring_ical_events
        import x_wr_timezone
    except ImportError as e:
        print(f"mars-shell: calendar: {e}", file=sys.stderr, flush=True)
        return days
    today = dt.date.today()
    lo = (today.replace(day=1) - dt.timedelta(days=31 * BACK_MONTHS)).replace(day=1)
    hi = today + dt.timedelta(days=AHEAD_DAYS)
    for url, color, _name in calendars:
        if fetch:
            try:
                download(url)
            except Exception as e:  # offline, a revoked link: keep showing what's cached
                print(f"mars-shell: calendar: download failed: {type(e).__name__}: {e}", file=sys.stderr, flush=True)
        try:
            cal = icalendar.Calendar.from_ical(cached(url).read_bytes())
            cal = x_wr_timezone.to_standard(cal)
            events = expand(cal, color, lo, hi)
        except FileNotFoundError:
            continue
        except Exception as e:
            print(f"mars-shell: calendar: unreadable: {type(e).__name__}: {e}", file=sys.stderr, flush=True)
            continue
        for e in events:
            last = (e.end - dt.timedelta(microseconds=1)).date() if e.end > e.start else e.start.date()
            d = e.start.date()
            while d <= last:
                days.setdefault(d, []).append(e)
                d += dt.timedelta(days=1)
    for evs in days.values():
        evs.sort(key=lambda e: (not e.all_day, e.start, e.title))
    return days


def expand(cal, color: str, lo: dt.date, hi: dt.date) -> list[Event]:
    import recurring_ical_events
    me = "mailto:" + str(cal.get("X-WR-CALNAME", "")).lower()  # Google names a person's calendar by their address
    out = []
    for ev in recurring_ical_events.of(cal).between(lo, hi):
        if str(ev.get("STATUS", "")).upper() == "CANCELLED" or declined(ev, me):
            continue
        start = ev.decoded("DTSTART")
        if "DTEND" in ev:
            end = ev.decoded("DTEND")
        elif "DURATION" in ev:
            end = start + ev.decoded("DURATION")
        else:
            end = start + dt.timedelta(days=1) if not isinstance(start, dt.datetime) else start
        all_day = not isinstance(start, dt.datetime)
        out.append(Event(local(start), local(end), all_day, str(ev.get("SUMMARY", "")).strip() or "Untitled",
                         color, meeting(ev)))
    return out


def local(t) -> dt.datetime:
    """A date or datetime as an aware local datetime (a date: its midnight; a floating
    time: as it reads, here)."""
    if not isinstance(t, dt.datetime):
        t = dt.datetime(t.year, t.month, t.day)
    return t.astimezone()


def declined(ev, me: str) -> bool:
    attendees = ev.get("ATTENDEE", [])
    if not isinstance(attendees, list):
        attendees = [attendees]
    return any(str(a).lower() == me and str(a.params.get("PARTSTAT", "")).upper() == "DECLINED" for a in attendees)


def meeting(ev) -> str:
    for field in ("URL", "X-GOOGLE-CONFERENCE", "LOCATION", "DESCRIPTION"):
        if m := MEETING.search(str(ev.get(field, ""))):
            return m.group(0).rstrip(".,);")
    return ""
