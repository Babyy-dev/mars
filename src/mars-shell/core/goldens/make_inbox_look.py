#!/usr/bin/env python3
import json
import os
import random
import sys
import time
import warnings
from pathlib import Path
from types import SimpleNamespace

HERE = Path(__file__).resolve().parent
sys.path.insert(0, str(HERE))
sys.path.insert(0, str(HERE.parents[2] / "mars-legacy"))
warnings.simplefilter("ignore")

from mars_shell.panels.inbox import apps, look
from mars_shell.panels.inbox.chat import bubble, cards, details, find, more, msginfo, poll
from styled_text import styled
from mars_shell.panels.inbox.apps.whatsapp import status

R = random.Random(20261115)
OUT = HERE / "inbox_look.jsonl"

TEXTS = [
    "", " ", "plain", "*bold*", "_it_", "~gone~", "`code`", "*a _b* c_", "a*b*c", "snake_case_name",
    "https://example.org/a_b_c_d?x=*y*", "see https://example.org/x_y. ok", "```block *not* bold```",
    "```\nmulti\nline\n```", "a\nb\n\nc", "  lead and trail  ", "*bold*text", "word *bold* word",
    "**double**", "* bullet", "- item", "> quote", "_*nested*_", "*_both_*", "`a` and `b`", "``",
    "*\n*", "*a\nb*", "*a *", "* a*", "_é_", "_अ_", "x_é_", "*ü*!", "tab\tsep", "nb sp", "fs\x1cx",
    "http://a.b/(c)", "http://a.b/c)", "ftp://no", "https://", "<https://x.y/z>", "\"https://q.r/s\"",
    "Photo: the *receipt*", "😀 *ok* 😀", "~*~", "_ _", "*x*y*z*", "a`b`c", "(`x`)", "`x`!", "`x\ny`",
    "``` a ``` b ```", "```x``` *y* ```z```", " line sep", "x　y",
]
ALPHABET = list("ab Z9_*~`\n\t.,!:/-()é") + ["अ", "😀", "https://e.org/p_q", "http://x.y/", "```", " ",
                                              "\x1c", " ", "Ä", "٣", "_x_", "*y*", "́"]


def texts():
    out = list(TEXTS)
    for _ in range(2500):
        out.append("".join(R.choice(ALPHABET) for _ in range(R.randint(0, 24))))
    return out


ZONES = ["Asia/Kolkata", "Europe/Berlin", "America/New_York", "UTC", "Australia/Lord_Howe", "Pacific/Apia"]
NOWS = [1794729600, 1794772800, 1774749600, 1774789200, 1792890000, 1762300000, 1767225599, 1767225600,
        1735689600, 1704067200]
OFFSETS = [0, 1, 59, 60, 61, 3599, 3600, 3601, 7200, 43200, 86399, 86400, 86401, 2 * 86400, 6 * 86400,
           7 * 86400 - 1, 7 * 86400, 7 * 86400 + 1, 30 * 86400, 299 * 86400, 300 * 86400, 301 * 86400,
           400 * 86400, -60, -86400]


def times():
    for zone in ZONES:
        os.environ["TZ"] = zone
        time.tzset()
        for now in NOWS:
            ts = [now - o for o in OFFSETS] + [now - R.randint(0, 420 * 86400) for _ in range(40)]
            ts += [now - R.randint(0, 3 * 86400) for _ in range(20)] + [0]
            fake = SimpleNamespace(time=lambda now=now: now, localtime=time.localtime, strftime=time.strftime,
                                   mktime=time.mktime)
            look.time = fake
            status.time = fake
            for t in ts:
                yield {"zone": zone, "now": now, "t": t, "when": look.when(t), "day_name": look.day_name(t) if t else None,
                       "last_seen": more.last_seen(t) if t else None, "ago": status.ago(t),
                       "receipt": msginfo.moment(t) if t else None}


def chats():
    keys = ["archived", "unread", "marked", "mentioned", "muted", "stranger", "group"]
    for _ in range(600):
        chat = {k: R.choice([False, True, 0, 1, 3]) for k in keys if R.random() < 0.7}
        if R.random() < 0.8:
            chat["service"] = R.choice(["WhatsApp", "Telegram", "Gmail", "Demo", "whatsapp", ""])
        yield {"chat": chat, "for_you": apps.for_you(chat)}


NAMES = ["Alice", "Alice K", "all", "Dev_1", "", "a*b", "<x>", "Grace Evans", "R&D", "é"]
MARKUP_EXTRA = [
    "hi @Alice K and @Alice", "@all *now*", "@Dev_1x no", "@Dev_1 yes", "mail @a*b* x", "@<x> & @R&D",
    "> quoted\n> again\nnot", "- one\n- two\n* three", "a\n> b", "x https://e.org/a\n> q", "```\n> no\n```\n> yes",
    "it's \"quoted\" & <tagged>", "ctl \x01 \x07 \x7f \x85 \x9f end", "nbsp\u00a0here", "thin\u2009space",
    "two  spaces", "trail ", "\ttab", "a\u2028b", "*a* _b_ ~c~ `d`", "``` `x` *y* ```", "`*not*` *yes*",
    "@Alice's", "@Alice_", "@Aliceé", "@é ok", "see https://x.y/@Alice", "*@Alice*", "_x @Alice y_",
]
CODE_TEXTS = [
    "Your OTP is 482913", "Code: 123-456 for login", "PIN 4821", "pin 4821", "Rs 4821 OTP", "₹4821 otp",
    "INR 482913 is your code", "verify 2024", "verify 1999 now", "code 12.345", "code 1,250", "code 28.6129",
    "one-time password 99887766", "one time 123456789", "sign-in 12345", "signin 12345", "2FA: 111 222",
    "password 12 34", "passcode ٣٤٥٦٧", "Code 0000", "use code 7777!", "code_7777", "code 7777x",
    "the code is $1234 or 5678", "€ 5678 code", "No digits code", "otp4821", "OTP:4821", "login 123 456 789",
    "verification 1234.", "LOGIN 123456", "Pin 1234", "x1234 code", "code 12345678901",
]
EMOJI_TEXTS = [
    "😀", "😀😀😀", "👍🏽", "❤️", "❤", "🇮🇳", "👨‍👩‍👧", " 😀 ", "😀 😀", "ok", "😀ok", "1️⃣", "™", "©️",
    "🏳️‍🌈", "😀" * 12, "😀" * 13, "☕", "⭐", "✌🏽", "✌", "↔", "↔️", "⌚", "▶", "◀️", "⬆", "〰", "㊗",
    "❤ 2 👍", "❤️ 👍 3", "", "\u200d", "\ufe0f", "🧑‍🚀", "🫠", "🪿", "🀄",
]
SEARCH_TEXTS = [("Did you see the *forecast*?", "fore"), ("hello\nworld  there", "world t"),
                ("x" * 80 + "needle" + "y" * 200, "needle"), ("nothing here", "zzz"), ("Café crème", "CRÈME"),
                ("<b>&</b>", "&"), ("İstanbul", "i̇"), ("ﬃ office", "office"), ("ab" * 100, "b"), ("", "a"),
                ("short", "SHORT"), ("😀 smile 😀", "smile")]


def markups():
    out = [(t, []) for t in TEXTS + MARKUP_EXTRA]
    out += [(t, R.sample(NAMES, R.randint(1, 4))) for t in MARKUP_EXTRA]
    alphabet = ALPHABET + ["@Alice", "@Alice K", "@all", "> ", "- ", "* ", "&", "<", "\"", "'", "\x01", "\u2009"]
    for _ in range(2500):
        text = "".join(R.choice(alphabet) for _ in range(R.randint(0, 24)))
        out.append((text, R.sample(NAMES, R.randint(0, 3)) if R.random() < 0.4 else []))
    for text, mentions in out:
        yield {"markup": text, "mentions": mentions, "pango": look.markup(text, mentions),
               "styled": styled(look.markup(text, mentions))}


def small_rules():
    for text in CODE_TEXTS + [t for t, _ in markups_alphabet(300)]:
        yield {"code": text, "out": look.one_time_code(text)}
    for text in EMOJI_TEXTS + TEXTS:
        yield {"big": text, "out": look.big(text), "emoji_style": look.emoji_style(text)}
    for seconds in [0, 1, 59, 60, 61, 599, 3599, 3600, 3661, 86399, 86400, 360000] + R.sample(range(100000), 30):
        yield {"length": seconds, "out": bubble.length(seconds)}
    for size in [0, 1, 499, 500, 501, 1499, 1500, 2500, 99999, 100000, 100001, 149999, 150000, 2_000_000,
                 999_949_999] + R.sample(range(10**9), 30):
        yield {"size": size, "out": bubble.size_text(size)}
    for n in [0, 1, 999, 1000, 1049, 1050, 1099, 9999, 9950, 10000, 10500, 99999, 999999, 1000000, 1050000,
              9999999, 10000000, 123456789]:
        yield {"counted": n, "out": bubble.counted(n)}
    for selectable in range(-1, 6):
        for options in range(0, 6):
            yield {"asks": [selectable, options], "out": poll.asks(selectable, options)}
    for url in ["https://www.example.org/a", "example.org", "http://Sub.Example.ORG:8080/x", "www.x.y", "", "://",
                "https://", "ftp://f.g/h", "https://[::1]/x", "https://user@host.io/p", "notaurl"]:
        yield {"site": url, "out": cards.site(url)}
    mimes = ["application/pdf", "", "text/plain", "application/vnd.ms-excel", "application/zip", "image/png",
             "application/vnd.openxmlformats-officedocument.presentationml.presentation", "audio/mpeg",
             "application/x-7z-compressed", "application/octet-stream", "video/mp4", "application/x-made-up"]
    names = ["report.PDF", "sheet.xlsx", "deck.key", "notes", "a.tar.gz", "Document", "x.md", "y.weird", "z.",
             "data.csv", "photo.jpg", ".hidden"]
    for mime in mimes:
        for name in names:
            yield {"kind_of": [mime, name], "out": list(cards.kind_of(mime, name))}
    for seconds in [0, 3600, 86400, 7 * 86400, 90 * 86400, 2 * 86400, 7200, 5400, 100]:
        yield {"expiration": seconds, "out": details.length_name(seconds)}
    for text, query in SEARCH_TEXTS:
        yield {"excerpt": text, "query": query, "styled": styled(find.excerpt(text, query))}


def markups_alphabet(n):
    alphabet = ["code", "OTP", "pin", "PIN", "otp", " ", "1", "2", "9", "0", "-", ".", ",", "₹", "rs", "$", "x",
                "19", "20", "\n", "_", "٣", "verify"]
    return [("".join(R.choice(alphabet) for _ in range(R.randint(0, 14))), None) for _ in range(n)]


def main():
    with OUT.open("w") as f:
        for text in texts():
            f.write(json.dumps({"plain": text, "out": look.plain(text)}, ensure_ascii=False) + "\n")
        for case in times():
            f.write(json.dumps(case, ensure_ascii=False) + "\n")
        for case in chats():
            f.write(json.dumps(case, ensure_ascii=False) + "\n")
        for case in markups():
            f.write(json.dumps(case, ensure_ascii=False) + "\n")
        for case in small_rules():
            f.write(json.dumps(case, ensure_ascii=False) + "\n")
    print(f"wrote {OUT}")


if __name__ == "__main__":
    main()
