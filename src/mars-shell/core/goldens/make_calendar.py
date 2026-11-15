#!/usr/bin/env python3
import datetime as real_dt
import hashlib
import importlib
import json
import os
import random
import re
import sys
import time
import types
import warnings
from pathlib import Path

HERE = Path(__file__).resolve().parent
sys.path.insert(0, str(HERE.parents[2] / "mars-legacy"))
warnings.simplefilter("ignore")

events = importlib.import_module("mars_shell.panels.calendar.events")

R = random.Random(20261115)
REAL_OUT = Path(os.environ.get("XDG_CACHE_HOME") or Path.home() / ".cache") / "mars/core-goldens/calendar"


def shim_today(day):
    class D(real_dt.date):
        @classmethod
        def today(cls):
            return cls(day.year, day.month, day.day)
    events.dt = types.SimpleNamespace(date=D, datetime=real_dt.datetime, timedelta=real_dt.timedelta)


def run_gather(files, colors, today, tz):
    os.environ["TZ"] = tz
    time.tzset()
    shim_today(today)
    cals = [events.Calendar(f"https://example.invalid/{i}", c, f"Cal {i}") for i, c in enumerate(colors)]
    paths = {c.url: f for c, f in zip(cals, files)}
    events.configured = lambda: cals
    events.cached = lambda url: paths[url]
    days = events.gather(fetch=False)
    out = {}
    for d in sorted(days):
        out[d.isoformat()] = [[e.start.isoformat(), e.start.timestamp(), e.end.isoformat(), e.end.timestamp(), e.all_day,
                               e.title, e.color, e.link, e.key] for e in days[d]]
    return out


def cal(*events_, head=""):
    body = "".join(events_)
    return f"BEGIN:VCALENDAR\r\nVERSION:2.0\r\nPRODID:-//mars//golden//EN\r\n{head}{body}END:VCALENDAR\r\n"


def ev(uid, *lines):
    return "BEGIN:VEVENT\r\nUID:" + uid + "\r\n" + "".join(l + "\r\n" for l in lines) + "END:VEVENT\r\n"


VTZ_CUSTOM = ("BEGIN:VTIMEZONE\r\nTZID:Custom/Plus3\r\nBEGIN:STANDARD\r\nDTSTART:19700101T000000\r\n"
              "TZOFFSETFROM:+0300\r\nTZOFFSETTO:+0300\r\nTZNAME:P3\r\nEND:STANDARD\r\nEND:VTIMEZONE\r\n")

SYNTHETIC = {
    "basic": cal(
        ev("b1", "DTSTART:20261116T093000Z", "DTEND:20261116T103000Z", "SUMMARY:UTC meeting"),
        ev("b2", "DTSTART;TZID=Asia/Kolkata:20261117T090000", "DTEND;TZID=Asia/Kolkata:20261117T093000", "SUMMARY:Kolkata standup"),
        ev("b3", "DTSTART:20261118T140000", "DTEND:20261118T150000", "SUMMARY:Floating"),
        ev("b4", "DTSTART;VALUE=DATE:20261120", "DTEND;VALUE=DATE:20261121", "SUMMARY:One day"),
        ev("b5", "DTSTART;VALUE=DATE:20261123", "DTEND;VALUE=DATE:20261127", "SUMMARY:Trip"),
        ev("b6", "DTSTART:20261119T120000Z", "DURATION:PT45M", "SUMMARY:With a duration"),
        ev("b7", "DTSTART:20261119T200000Z", "SUMMARY:No end"),
        ev("b8", "DTSTART;VALUE=DATE:20261201", "SUMMARY:All day, no end"),
        ev("b9", "DTSTART;VALUE=DATE:20261202", "DURATION:PT1H", "SUMMARY:Date with hours"),
        ev("b10", "DTSTART;VALUE=DATE:20261203", "DURATION:P2D", "SUMMARY:Date for two days"),
        ev("b11", "DTSTART:20261121T230000Z", "DTEND:20261122T013000Z", "SUMMARY:Past midnight"),
        ev("b12", "DTSTART:20261124T100000Z", "DTEND:20261124T090000Z", "SUMMARY:End before start"),
        ev("b13", "DTSTART;TZID=Europe/Berlin:20261125T235000", "DTEND;TZID=America/New_York:20261125T190000",
           "SUMMARY:Two zones"),
        ev("b14", "DTSTART;VALUE=DATE:20261220", "DTEND:20261221T120000Z", "SUMMARY:Date to datetime"),
    ),
    "repeats": cal(
        ev("r1", "DTSTART;TZID=Asia/Kolkata:20260901T110000", "DTEND;TZID=Asia/Kolkata:20260901T120000",
           "RRULE:FREQ=WEEKLY;WKST=SU;UNTIL=20270115T055959Z;BYDAY=TU,FR", "SUMMARY:Twice weekly"),
        ev("r2", "DTSTART:20261101T080000Z", "DTEND:20261101T083000Z", "RRULE:FREQ=DAILY;INTERVAL=2;COUNT=10", "SUMMARY:Every other day"),
        ev("r3", "DTSTART;VALUE=DATE:20260131", "DTEND;VALUE=DATE:20260201", "RRULE:FREQ=MONTHLY;BYMONTHDAY=-1", "SUMMARY:Month end"),
        ev("r4", "DTSTART:20260908T150000Z", "DTEND:20260908T160000Z", "RRULE:FREQ=MONTHLY;BYDAY=2TU", "SUMMARY:Second Tuesday"),
        ev("r5", "DTSTART:20260925T150000Z", "DTEND:20260925T160000Z", "RRULE:FREQ=MONTHLY;BYDAY=-1FR", "SUMMARY:Last Friday"),
        ev("r6", "DTSTART;VALUE=DATE:20260424", "DTEND;VALUE=DATE:20260425", "RRULE:FREQ=YEARLY;BYMONTH=4;BYDAY=-1FR",
           "SUMMARY:April's last Friday"),
        ev("r7", "DTSTART;VALUE=DATE:20240229", "DTEND;VALUE=DATE:20240301",
           "RRULE:FREQ=YEARLY;WKST=MO;INTERVAL=1;BYMONTHDAY=29;BYMONTH=2", "SUMMARY:Leap day"),
        ev("r8", "DTSTART;VALUE=DATE:20101126", "DTEND;VALUE=DATE:20101127", "RRULE:FREQ=YEARLY", "SUMMARY:Birthday"),
        ev("r9", "DTSTART;TZID=Europe/Berlin:20261004T180000", "DTEND;TZID=Europe/Berlin:20261004T190000",
           "RRULE:FREQ=WEEKLY;INTERVAL=2;WKST=SU;BYDAY=SU,MO", "SUMMARY:Fortnightly, week from Sunday"),
        ev("r10", "DTSTART:20260930T170000Z", "DTEND:20260930T173000Z",
           "RRULE:FREQ=MONTHLY;BYDAY=MO,TU,WE,TH,FR;BYSETPOS=-1", "SUMMARY:Last weekday"),
        ev("r11", "DTSTART:20261110T090000", "DTEND:20261110T091500", "RRULE:FREQ=DAILY;BYHOUR=9,17;COUNT=12",
           "SUMMARY:Twice a day, floating"),
        ev("r12", "DTSTART;VALUE=DATE:20260831", "RRULE:FREQ=MONTHLY;BYMONTHDAY=31", "SUMMARY:The 31st"),
        ev("r13", "DTSTART;TZID=Asia/Kolkata:20261012T101500", "DTEND;TZID=Asia/Kolkata:20261012T104500",
           "RRULE:FREQ=WEEKLY;UNTIL=20261231", "SUMMARY:Until a date, aware start"),
        ev("r14", "DTSTART;TZID=Asia/Kolkata:20261013T101500", "DTEND;TZID=Asia/Kolkata:20261013T104500",
           "RRULE:FREQ=WEEKLY;UNTIL=20261222T101500", "SUMMARY:Until naive, aware start"),
        ev("r15", "DTSTART;VALUE=DATE:20261014", "DTEND;VALUE=DATE:20261015", "RRULE:FREQ=WEEKLY;UNTIL=20261216T000000Z",
           "SUMMARY:All day, until in UTC"),
        ev("r17", "DTSTART:20261016T060000Z", "DTEND:20261016T070000Z", "RRULE:FREQ=WEEKLY;WKST=MO;UNTIL=20261204T060000Z",
           "SUMMARY:Weekly no BYDAY"),
        ev("r18", "DTSTART:20261017T060000", "DTEND:20261017T070000", "RRULE:FREQ=DAILY;UNTIL=20261025T060000Z",
           "SUMMARY:Floating, until in UTC"),
        ev("r19", "DTSTART;VALUE=DATE:20250101", "RRULE:FREQ=YEARLY;BYMONTH=1,7;BYMONTHDAY=1,15", "SUMMARY:Four a year"),
        ev("r20", "DTSTART:20261001T100000Z", "DTEND:20261001T110000Z", "RRULE:FREQ=MONTHLY;INTERVAL=3;BYMONTHDAY=1,-1",
           "SUMMARY:Quarterly edges"),
        ev("r21", "DTSTART:20260105T080000Z", "DURATION:PT30M", "RRULE:FREQ=YEARLY;BYYEARDAY=1,100,-1", "SUMMARY:Year days"),
        ev("r22", "DTSTART:20261103T190000Z", "DTEND:20261103T200000Z", "RRULE:FREQ=WEEKLY;BYDAY=1TU,WE", "SUMMARY:Numbered weekday weekly"),
    ),
    "exceptions": cal(
        ev("x1", "DTSTART;TZID=Asia/Kolkata:20261102T100000", "DTEND;TZID=Asia/Kolkata:20261102T103000",
           "RRULE:FREQ=DAILY;COUNT=20", "EXDATE;TZID=Asia/Kolkata:20261104T100000,20261106T100000",
           "EXDATE;VALUE=DATE:20261110", "EXDATE:20261112T043000Z", "SEQUENCE:1", "SUMMARY:Daily with exceptions"),
        ev("x1", "RECURRENCE-ID;TZID=Asia/Kolkata:20261105T100000", "DTSTART;TZID=Asia/Kolkata:20261105T150000",
           "DTEND;TZID=Asia/Kolkata:20261105T160000", "SEQUENCE:2", "SUMMARY:Daily, moved"),
        ev("x1", "RECURRENCE-ID;TZID=Asia/Kolkata:20261107T100000", "DTSTART;TZID=Asia/Kolkata:20261107T100000",
           "DTEND;TZID=Asia/Kolkata:20261107T103000", "STATUS:CANCELLED", "SUMMARY:Daily, cancelled"),
        ev("x1", "RECURRENCE-ID:20261108T043000Z", "DTSTART;TZID=Asia/Kolkata:20261108T110000",
           "DTEND;TZID=Asia/Kolkata:20261108T113000", "SUMMARY:Daily, moved by its UTC id"),
        ev("x2", "DTSTART:20261116T100000Z", "DTEND:20261116T110000Z", "RRULE:FREQ=WEEKLY;COUNT=6", "SUMMARY:Weekly"),
        ev("x2", "RECURRENCE-ID:20261130T100000Z", "DTSTART:20270320T100000Z", "DTEND:20270320T110000Z",
           "SUMMARY:Weekly, moved far"),
        ev("x2", "RECURRENCE-ID:20270601T100000Z", "DTSTART:20261201T130000Z", "DTEND:20261201T140000Z",
           "SUMMARY:Moved in from outside the series"),
        ev("x3", "DTSTART:20261117T070000Z", "DTEND:20261117T080000Z", "RRULE:FREQ=WEEKLY;COUNT=8", "SUMMARY:Then changed"),
        ev("x3", "RECURRENCE-ID;RANGE=THISANDFUTURE:20261201T070000Z", "DTSTART:20261201T090000Z",
           "DTEND:20261201T093000Z", "SUMMARY:Changed from here on"),
        ev("x4", "DTSTART:20261118T120000Z", "DTEND:20261118T123000Z", "RDATE:20261125T150000Z,20261126T150000Z",
           "RDATE;VALUE=PERIOD:20261127T080000Z/20261127T100000Z,20261128T080000Z/PT3H", "SUMMARY:With extra dates"),
        ev("x5", "DTSTART:20261119T120000Z", "DTEND:20261119T123000Z", "SEQUENCE:0", "SUMMARY:Old version"),
        ev("x5", "DTSTART:20261119T130000Z", "DTEND:20261119T133000Z", "SEQUENCE:3", "SUMMARY:New version"),
        ev("x6", "RECURRENCE-ID:20261120T100000Z", "DTSTART:20261120T110000Z", "DTEND:20261120T113000Z",
           "SUMMARY:Only a modification"),
        ev("x7", "DTSTART;VALUE=DATE:20261102", "DTEND;VALUE=DATE:20261103", "RRULE:FREQ=WEEKLY;COUNT=5",
           "EXDATE;VALUE=DATE:20261109", "SUMMARY:All-day weekly, one off"),
        ev("x7", "RECURRENCE-ID;VALUE=DATE:20261116", "DTSTART;VALUE=DATE:20261117", "DTEND;VALUE=DATE:20261119",
           "SUMMARY:All-day weekly, moved"),
    ),
    "dst": cal(
        ev("d1", "DTSTART;TZID=America/New_York:20260301T023000", "DTEND;TZID=America/New_York:20260301T033000",
           "RRULE:FREQ=WEEKLY;COUNT=4", "SUMMARY:In the spring gap"),
        ev("d2", "DTSTART;TZID=America/New_York:20261025T013000", "DTEND;TZID=America/New_York:20261025T023000",
           "RRULE:FREQ=WEEKLY;COUNT=4", "SUMMARY:In the autumn fold"),
        ev("d3", "DTSTART;TZID=Europe/Berlin:20261018T090000", "DTEND;TZID=Europe/Berlin:20261018T100000",
           "RRULE:FREQ=WEEKLY;UNTIL=20261231T080000Z", "SUMMARY:Berlin across the change"),
        ev("d4", "DTSTART;TZID=Africa/Cairo:20261020T140000", "DTEND;TZID=Africa/Cairo:20261020T150000",
           "RRULE:FREQ=WEEKLY;BYDAY=TU", "EXDATE;TZID=Africa/Cairo:20261103T140000", "SUMMARY:Cairo"),
        ev("d5", "DTSTART;TZID=Custom/Plus3:20261121T100000", "DTEND;TZID=Custom/Plus3:20261121T110000",
           "SUMMARY:Custom zone"),
        ev("d6", "DTSTART;TZID=America/New_York:20261101T001500", "DURATION:PT3H", "SUMMARY:Over the fold"),
        head=VTZ_CUSTOM,
    ),
    "xwr": cal(
        ev("w1", "DTSTART:20261020T140000Z", "DTEND:20261020T150000Z", "RRULE:FREQ=WEEKLY;UNTIL=20261215T140000Z",
           "SUMMARY:UTC series in New York"),
        ev("w2", "DTSTART:20261121T090000", "DTEND:20261121T100000", "SUMMARY:Floating in New York"),
        ev("w3", "DTSTART;TZID=Asia/Kolkata:20261122T090000", "DTEND;TZID=Asia/Kolkata:20261122T100000",
           "SUMMARY:Own zone"),
        ev("w4", "DTSTART:20261024T140000Z", "DTEND:20261024T150000Z", "RRULE:FREQ=WEEKLY;COUNT=5",
           "EXDATE:20261107T140000Z", "SUMMARY:UTC exdate"),
        head="X-WR-CALNAME:someone@example.com\r\nX-WR-TIMEZONE:America/New_York\r\n",
    ),
    "people": cal(
        ev("p1", "DTSTART:20261116T050000Z", "DTEND:20261116T060000Z", "SUMMARY:I declined",
           "ATTENDEE;CN=Me;PARTSTAT=DECLINED:mailto:Someone@Example.com",
           "ATTENDEE;CN=\"Other, Person\";PARTSTAT=ACCEPTED:mailto:other@example.com"),
        ev("p2", "DTSTART:20261116T070000Z", "DTEND:20261116T080000Z", "SUMMARY:I accepted",
           "ATTENDEE;PARTSTAT=ACCEPTED:mailto:someone@example.com"),
        ev("p3", "DTSTART:20261116T090000Z", "DTEND:20261116T100000Z", "SUMMARY:Someone else declined",
           "ATTENDEE;PARTSTAT=DECLINED:mailto:other@example.com"),
        ev("p4", "DTSTART:20261116T110000Z", "DTEND:20261116T120000Z", "SUMMARY:Uppercase MAILTO",
           "ATTENDEE;PARTSTAT=declined:MAILTO:SOMEONE@EXAMPLE.COM"),
        ev("t1", "DTSTART:20261117T050000Z", "DTEND:20261117T060000Z", "SUMMARY:  Commas\\, semis\\; and\\nlines \\\\ ok  "),
        ev("t2", "DTSTART:20261117T070000Z", "DTEND:20261117T080000Z", "SUMMARY:   "),
        ev("t3", "DTSTART:20261117T090000Z", "DTEND:20261117T100000Z"),
        ev("t4", "DTSTART:20261117T110000Z", "DTEND:20261117T120000Z", "SUMMARY:Zoom",
           "LOCATION:https://us02web.zoom.us/j/123456789?pwd=abc.", "DESCRIPTION:see https://meet.google.com/abc-defg-hij"),
        ev("t5", "DTSTART:20261117T130000Z", "DTEND:20261117T140000Z", "SUMMARY:Meet in the description",
           "DESCRIPTION:Join: https://meet.google.com/xyz-abcd-efg.\\nOr call."),
        ev("t6", "DTSTART:20261117T150000Z", "DTEND:20261117T160000Z", "SUMMARY:Teams",
           "URL:https://teams.microsoft.com/l/meetup-join/19%3ameeting_abc%40thread.v2/0?context=x);"),
        ev("t7", "DTSTART:20261117T170000Z", "DTEND:20261117T180000Z", "SUMMARY:Conference",
           "X-GOOGLE-CONFERENCE:https://meet.google.com/qrs-tuvw-xyz"),
        ev("t8", "DTSTART:20261117T190000Z", "DTEND:20261117T200000Z",
           "SUMMARY:A long title that is folded over more than one line of the file and goes on",
           "DESCRIPTION:folded https://zoom.us/my/someone and more"),
        ev("t9", "DTSTART:20261118T050000Z", "DTEND:20261118T060000Z", "SUMMARY:Tentative", "STATUS:TENTATIVE"),
        ev("t10", "DTSTART:20261118T070000Z", "DTEND:20261118T080000Z", "SUMMARY:Cancelled", "STATUS:cancelled"),
        head="X-WR-CALNAME:Someone@example.com\r\n",
    ),
    "edges": cal(
        ev("e1", "DTSTART;VALUE=DATE:20260730", "DTEND;VALUE=DATE:20260801", "SUMMARY:Ends at a window's start"),
        ev("e2", "DTSTART;VALUE=DATE:20260731", "DTEND;VALUE=DATE:20260802", "SUMMARY:Overlaps a window's start"),
        ev("e3", "DTSTART:20260801T000000", "SUMMARY:Zero length at a start"),
        ev("e3b", "DTSTART:20261201T000000", "SUMMARY:Zero length at another start"),
        ev("e4", "DTSTART;TZID=Asia/Kolkata:20260731T230000", "DTEND;TZID=Asia/Kolkata:20260801T010000",
           "SUMMARY:Over a start, aware"),
        ev("e4b", "DTSTART;TZID=America/New_York:20261130T230000", "DTEND;TZID=America/New_York:20261201T010000",
           "SUMMARY:Over a start, New York"),
        ev("e5", "DTSTART;VALUE=DATE:20271219", "DTEND;VALUE=DATE:20271221", "SUMMARY:Over an end"),
        ev("e5b", "DTSTART;VALUE=DATE:20271220", "DTEND;VALUE=DATE:20271221", "SUMMARY:At an end"),
        ev("e5c", "DTSTART:20271205T000000", "SUMMARY:Zero length at an end"),
        ev("e6", "DTSTART;TZID=Nowhere/Unknown:20261121T100000", "DTEND;TZID=Nowhere/Unknown:20261121T110000",
           "SUMMARY:Unknown zone"),
        ev("e7", "DTSTART;VALUE=DATE:20260627", "DTEND;VALUE=DATE:20260703", "RRULE:FREQ=WEEKLY;COUNT=30",
           "SUMMARY:Long weekly, over the starts"),
        ev("e8", "DTSTART:20260629T200000Z", "DTEND:20260702T040000Z", "RRULE:FREQ=MONTHLY;COUNT=8",
           "SUMMARY:Long monthly, timed"),
        ev("e9", "DTSTART:20261110T090000Z", "DTEND:20261110T100000Z", "RRULE:FREQ=WEEKLY;COUNT=6", "SUMMARY:Then far"),
        ev("e9", "RECURRENCE-ID;RANGE=THISANDFUTURE:20261124T090000Z", "DTSTART:20261121T090000Z",
           "DTEND:20261125T100000Z", "SUMMARY:Earlier and longer from here on"),
    ),
}


def fold(text):
    out = []
    for line in text.split("\r\n"):
        while len(line.encode()) > 75:
            cut = 75
            while len(line[:cut].encode()) > 75:
                cut -= 1
            out.append(line[:cut])
            line = " " + line[cut:]
        out.append(line)
    return "\r\n".join(out)


BAD = {"bad-zone": cal(ev("z1", "DTSTART:20261116T050000Z", "SUMMARY:x"), head="X-WR-TIMEZONE:Not/AZone\r\n"),
       "negcount": cal(ev("r16", "DTSTART:20261015T120000Z", "DTEND:20261015T130000Z",
                          "RRULE:FREQ=WEEKLY;COUNT=-3;UNTIL=20261210T120000Z", "SUMMARY:Negative count")),
       "negcount-floating": cal(ev("r16b", "DTSTART:20261015T120000", "DTEND:20261015T130000",
                                   "RRULE:FREQ=WEEKLY;UNTIL=20261210T120000Z;COUNT=-3", "SUMMARY:Negative count, floating")),
       "no-start": cal(ev("z2", "SUMMARY:no start"), ev("z3", "DTSTART:20261116T050000Z", "SUMMARY:fine"))}


def configs():
    out = []
    for text in ["", "# comment\n\nhttps://a.example/cal.ics purple Work Stuff\nwebcal://b.example/x teal\n"
                 "https://c.example/y Holidays in   India\n   https://d.example/z red\n#x\nhttps://e.example/1\n"
                 "https://f.example/2 notacolor name\nhttps://g.example/3\nhttps://h.example/4\nhttps://i.example/5\n"
                 "https://j.example/6\nhttps://k.example/7\n"]:
        cals = []
        events.CONFIG = Path("/nonexistent")
        tmp = HERE / ".cfg.tmp"
        tmp.write_text(text)
        events.CONFIG = tmp
        for c in events.configured():
            cals.append([c.url, c.color, c.name, c.where])
        tmp.unlink()
        out.append({"case": "config", "text": text, "out": cals})
    for url in ["https://calendar.google.com/calendar/ical/x/basic.ics", "https://outlook.office365.com/owa/calendar/x.ics",
                "webcal://p52-caldav.icloud.com/published/2/x", "https://WWW.Example.org/cal.ics", "https://user.fastmail.com/x",
                "nonsense", "https://office.example/x"]:
        out.append({"case": "where", "url": url, "out": events.Calendar(url, "accent", "").where,
                    "cache": events.cached(url).name})
    return out


def anonymize(text):
    lines, out, n = text.replace("\r\n ", "").replace("\n ", "").splitlines(), [], 0
    def h(s):
        return hashlib.sha256(s.encode()).hexdigest()[:10]
    for line in lines:
        m = re.match(r"^([A-Z-]+)((?:;[^:]*)?):(.*)$", line)
        if not m:
            out.append(line)
            continue
        name, params, value = m.groups()
        if name in ("SUMMARY",):
            value = f"Event {h(value)}" if value.strip() else value
        elif name in ("DESCRIPTION", "LOCATION", "URL", "X-GOOGLE-CONFERENCE", "COMMENT", "X-ALT-DESC"):
            n += 1
            value = (f"https://meet.google.com/{''.join(R.choice('abcdefghijklmnopqrstuvwxyz') for _ in range(3))}-"
                     f"{''.join(R.choice('abcdefghijklmnopqrstuvwxyz') for _ in range(4))}-"
                     f"{''.join(R.choice('abcdefghijklmnopqrstuvwxyz') for _ in range(3))}"
                     if "meet.google.com" in value or "zoom.us" in value or "teams.microsoft" in value else f"text {h(value)}")
            params = re.sub(r";ALTREP=\"[^\"]*\"", "", params)
        elif name in ("ATTENDEE", "ORGANIZER"):
            addr = value.lower().removeprefix("mailto:")
            value = f"mailto:{h(addr)}@example.com"
            params = re.sub(r"CN=(\"[^\"]*\"|[^;:]*)", "CN=someone", params)
        elif name == "X-WR-CALNAME":
            value = f"{h(value.lower())}@example.com"
        elif name in ("UID",):
            value = h(value)
        elif name in ("X-WR-CALDESC", "NAME", "DESCRIPTION"):
            value = f"text {h(value)}"
        out.append(f"{name}{params}:{value}")
    return "\r\n".join(out) + "\r\n"


class W:
    def __init__(self):
        self.text, self.classes, self.visible = None, set(), True

    def set_label(self, t): self.text = t
    def add_css_class(self, c): self.classes.add(c)
    def remove_css_class(self, c): self.classes.discard(c)
    def set_css_classes(self, cs): self.classes = set(cs)
    def set_visible(self, v): self.visible = bool(v)


def stand_row(e):
    return types.SimpleNamespace(sub=W(), widget=W(), join=W() if e.link else None)


def views(tz):
    from mars_shell.panels.calendar import panel as cpanel
    os.environ["TZ"] = tz
    time.tzset()
    today = real_dt.date(2026, 11, 16)
    shim_today(today)
    files = [HERE / "calendar" / f"{n}.ics" for n in ("basic", "people", "exceptions", "repeats")]
    cals = [events.Calendar(f"https://example.invalid/v{i}", "accent", "") for i in range(len(files))]
    paths = {c.url: f for c, f in zip(cals, files)}
    events.configured = lambda: cals
    events.cached = lambda url: paths[url]
    days = events.gather(fetch=False)
    out = []
    moments = [real_dt.datetime(2026, 11, 16, 0, 0, 0), real_dt.datetime(2026, 11, 16, 10, 59, 30, 250000),
               real_dt.datetime(2026, 11, 17, 11, 0, 0), real_dt.datetime(2026, 11, 17, 16, 52, 10, 500000),
               real_dt.datetime(2026, 11, 17, 18, 59, 59, 999999), real_dt.datetime(2026, 11, 24, 3, 0, 0)]
    for naive in moments:
        now = naive.astimezone()
        for day in sorted(d for d in days if real_dt.date(2026, 11, 15) <= d <= real_dt.date(2026, 11, 28)):
            me = types.SimpleNamespace(selected=day)
            for e in days[day]:
                row = stand_row(e)
                me.join_style = lambda r, ev, n: cpanel.CalendarPanel.join_style(me, r, ev, n)
                cpanel.CalendarPanel.event_sub(me, row, e, now)
                join = "hidden" if not row.join or not row.join.visible else ("primary" if "primary" in row.join.classes else "pill")
                out.append({"case": "sub", "tz": tz, "now": now.timestamp(), "day": day.isoformat(), "key": e.key,
                            "text": row.sub.text, "past": "past" in row.widget.classes, "join": join})
        for t in (today, today + real_dt.timedelta(days=1)):
            nb = W()
            made = []
            me = types.SimpleNamespace(today=t, days=days, next_box=nb, next_row=None,
                                       next_group=types.SimpleNamespace(clear=lambda: None, add=lambda w: None))
            me.event_row = lambda ev: made.append(stand_row(ev)) or made[-1]
            me.join_style = lambda r, ev, n: cpanel.CalendarPanel.join_style(me, r, ev, n)
            cpanel.CalendarPanel.show_next(me)
            nxt = None
            if nb.visible and me.next_row:
                nxt = {"key": me.next_row[0], "text": me.next_row[1].sub.text}
            out.append({"case": "next", "tz": tz, "now": real_dt.datetime.now().astimezone().timestamp(), "today": t.isoformat(),
                        "out": nxt, "frozen": False})
    return out


def frozen_next(tz):
    from mars_shell.panels.calendar import panel as cpanel
    os.environ["TZ"] = tz
    time.tzset()
    today = real_dt.date(2026, 11, 16)
    shim_today(today)
    files = [HERE / "calendar" / f"{n}.ics" for n in ("basic", "people", "exceptions", "repeats")]
    cals = [events.Calendar(f"https://example.invalid/n{i}", "accent", "") for i in range(len(files))]
    paths = {c.url: f for c, f in zip(cals, files)}
    events.configured = lambda: cals
    events.cached = lambda url: paths[url]
    days = events.gather(fetch=False)
    out = []
    for naive in [real_dt.datetime(2026, 11, 16, h, m, s) for h, m, s in
                  ((0, 0, 0), (5, 29, 59), (10, 15, 0), (14, 59, 0), (23, 30, 0))] + \
                 [real_dt.datetime(2026, 11, 17, h, m, s) for h, m, s in ((0, 0, 1), (11, 30, 0), (22, 0, 0))]:
        now = naive.astimezone()

        class Clock(real_dt.datetime):
            @classmethod
            def now(cls, tz=None):
                return now
        cpanel.dt = types.SimpleNamespace(datetime=Clock, date=real_dt.date, timedelta=real_dt.timedelta)
        t = naive.date()
        nb, made = W(), []
        me = types.SimpleNamespace(today=t, days=days, next_box=nb, next_row=None,
                                   next_group=types.SimpleNamespace(clear=lambda: None, add=lambda w: None))
        me.event_row = lambda ev: made.append(stand_row(ev)) or made[-1]
        me.join_style = lambda r, ev, n: cpanel.CalendarPanel.join_style(me, r, ev, n)
        cpanel.CalendarPanel.show_next(me)
        nxt = {"key": me.next_row[0], "text": me.next_row[1].sub.text} if nb.visible and me.next_row else None
        out.append({"case": "next", "tz": tz, "now": now.timestamp(), "today": t.isoformat(), "out": nxt})
    cpanel.dt = real_dt
    for s in [0, 0.0005, 0.001, 0.5, 59.2, 60, 61, 599.9, 3599, 3599.5, 3600, 3661, 7322.2, 86400 * 2 + 5, -3]:
        out.append({"case": "countdown", "secs": s, "out": cpanel.countdown(s)})
    for d in [real_dt.date(2026, 11, 16), real_dt.date(2026, 1, 1), real_dt.date(2027, 1, 3), real_dt.date(2026, 12, 31)]:
        out.append({"case": "hero", "today": d.isoformat(),
                    "out": [str(d.day), d.strftime("%A"), f"{d.strftime('%B')} · Week {d.isocalendar().week}"]})
        for delta in (-3, -1, 0, 1, 2, 40):
            day = d + real_dt.timedelta(days=delta)
            out.append({"case": "day_title", "today": d.isoformat(), "day": day.isoformat(),
                        "out": "Today" if delta == 0 else "Tomorrow" if delta == 1 else "Yesterday" if delta == -1
                        else day.strftime("%A %-d %B")})
    return out


def subs_only(tz):
    return [c for c in views(tz) if c["case"] == "sub"]


def main():
    out = configs()
    cal_dir = HERE / "calendar"
    cal_dir.mkdir(exist_ok=True)
    files = {}
    for name, text in {**SYNTHETIC, **BAD}.items():
        p = cal_dir / f"{name}.ics"
        p.write_text(fold(text) if name != "xwr" else text, newline="")
        files[name] = p
    colors = ["accent", "purple", "green", "orange", "yellow", "teal", "red", "accent", "purple"]
    names = list(files)
    for tz in ["Asia/Kolkata", "America/New_York"]:
        for today in [real_dt.date(2026, 11, 15), real_dt.date(2026, 10, 31), real_dt.date(2027, 3, 1)]:
            g = run_gather([files[n] for n in names], colors[:len(names)], today, tz)
            out.append({"case": "gather", "tz": tz, "today": today.isoformat(), "files": names,
                        "colors": colors[:len(names)], "days": g})
    for tz in ["Asia/Kolkata", "America/New_York"]:
        out += subs_only(tz) + frozen_next(tz)
    path = HERE / "calendar.jsonl"
    with open(path, "w") as f:
        for c in out:
            f.write(json.dumps(c, ensure_ascii=False) + "\n")
    print(f"{len(out)} cases -> {path}")


def real():
    src = Path(os.environ.get("XDG_CACHE_HOME") or Path.home() / ".cache") / "mars/calendars"
    REAL_OUT.mkdir(parents=True, exist_ok=True, mode=0o700)
    files = []
    for i, p in enumerate(sorted(src.glob("*.ics"))):
        q = REAL_OUT / f"real{i}.ics"
        q.write_text(anonymize(p.read_text(errors="replace")), newline="")
        files.append(q)
    out = []
    for tz in ["Asia/Kolkata", "Europe/Berlin"]:
        for today in [real_dt.date.today(), real_dt.date(2026, 3, 29), real_dt.date(2025, 12, 31)]:
            g = run_gather(files, ["accent", "teal", "red", "green"][:len(files)], today, tz)
            out.append({"case": "gather", "tz": tz, "today": today.isoformat(), "files": [f.name for f in files],
                        "colors": ["accent", "teal", "red", "green"][:len(files)], "days": g})
    with open(REAL_OUT / "real.jsonl", "w") as f:
        for c in out:
            f.write(json.dumps(c, ensure_ascii=False) + "\n")
    print(f"{len(files)} calendars, {sum(len(v) for c in out for v in c['days'].values())} day entries -> {REAL_OUT}")


if __name__ == "__main__":
    real() if "--real" in sys.argv else main()
