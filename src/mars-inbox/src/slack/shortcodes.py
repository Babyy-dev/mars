#!/usr/bin/env python3
"""Writes shortcodes.tsv from iamcal/emoji-data's emoji.json (MIT, Cal Henderson): the names
Slack gives emoji, each as "name<TAB>character".

    curl -LO https://raw.githubusercontent.com/iamcal/emoji-data/master/emoji.json
    python3 shortcodes.py emoji.json > shortcodes.tsv

Each emoji's first name comes first (the name a character is sent as), then its other names,
then its skin tones as Slack names them ("+1::skin-tone-3").
"""

import json
import sys

TONES = {"1F3FB": 2, "1F3FC": 3, "1F3FD": 4, "1F3FE": 5, "1F3FF": 6}


def character(unified):
    return "".join(chr(int(part, 16)) for part in unified.split("-"))


def main(path):
    with open(path, encoding="utf-8") as f:
        emoji = json.load(f)
    emoji.sort(key=lambda e: e.get("sort_order", 0))
    first, others, tones = [], [], []
    for e in emoji:
        names = e.get("short_names") or [e["short_name"]]
        char = character(e["unified"])
        first.append((names[0], char))
        others.extend((name, char) for name in names[1:])
        for tone, variation in sorted((e.get("skin_variations") or {}).items()):
            if tone in TONES:
                tones.append((f"{names[0]}::skin-tone-{TONES[tone]}", character(variation["unified"])))
    out = sys.stdout
    out.write("# Slack's emoji names, from iamcal/emoji-data (MIT, Copyright (c) 2013 Cal Henderson).\n")
    out.write("# Made by shortcodes.py; don't edit by hand.\n")
    for name, char in first + others + tones:
        out.write(f"{name}\t{char}\n")


if __name__ == "__main__":
    main(sys.argv[1])
