#!/usr/bin/env python3
import json
import re
import sys
from pathlib import Path

ROOT = Path(__file__).resolve().parent.parent
QML = ROOT / "ui" / "qml"
SETTINGS = QML / "settings"
SETTINGS_PARTS = QML / "design" / "parts" / "settings"
APP = SETTINGS / "SettingsApp.qml"
INDEX = SETTINGS / "index.json"
ROW_ROOT = "SettingsRow"
HEADER = "Header"

SECTION = re.compile(r'\{\s*key:\s*"([^"]+)",\s*name:\s*"([^"]+)"[^{}]*?page:\s*(\w+)\s*\}')
PAGE_COMPONENT = re.compile(r"Component\s*\{\s*id:\s*(\w+)\s*;?\s*([A-Z]\w*)\s*\{")
ROOT_TYPE = re.compile(r"^([A-Z]\w*)\s*\{", re.MULTILINE)
INLINE_COMPONENT = re.compile(r"\bcomponent\s+([A-Z]\w*)\s*:\s*([A-Z]\w*)\s*\{")
USED_TYPE = re.compile(r"\b([A-Z]\w*)\s*\{")
TOKEN = re.compile(
    r"(?P<note>\btitleColor\s*:\s*Theme\.alpha\(\s*Theme\.fg\s*,\s*Tokens\.secondaryAlpha\s*\)"
    r'|\brole\s*:\s*"(?:caption|sub|note)")'
    r'|(?P<prop>\b(?:title|text)\s*:\s*"(?:[^"\\\n]|\\.)*")'
    r"|(?P<choice>\bchoice\s*:\s*true\b)"
    r'|"(?:[^"\\\n]|\\.)*"'
    r"|'(?:[^'\\\n]|\\.)*'"
    r"|`(?:[^`\\]|\\.)*`"
    r"|(?P<typed>\b[A-Z][\w.]*)\s*\{"
    r"|(?P<open>\{)"
    r"|(?P<close>\})"
)
PROP = re.compile(r'(title|text)\s*:\s*"((?:[^"\\\n]|\\.)*)"')


def qml_files():
    return {path: path.read_text() for path in QML.rglob("*.qml")}


def page_files(files):
    by_type = {}
    for path in files:
        if path.is_relative_to(SETTINGS) or path.is_relative_to(SETTINGS_PARTS):
            by_type.setdefault(path.stem, []).append(path)
    return by_type


def row_types(files):
    bases = {}
    for path, text in files.items():
        found = ROOT_TYPE.search(text)
        if found:
            bases.setdefault(path.stem, set()).add(found.group(1))
        for name, base in INLINE_COMPONENT.findall(text):
            bases.setdefault(name, set()).add(base)
    rows = {ROW_ROOT}
    grew = True
    while grew:
        grew = False
        for name, named_bases in bases.items():
            if name not in rows and named_bases & rows:
                rows.add(name)
                grew = True
    return rows


def shown_title(frame, rows):
    if frame["choice"] or frame["note"] or frame["title"] is None:
        return None
    kind, value = frame["title"]
    if (kind == "title" and frame["type"] in rows) or (kind == "text" and frame["type"] == HEADER):
        return json.loads(f'"{value}"')
    return None


def titles_in(text, rows):
    found = set()
    stack = []
    for token in TOKEN.finditer(text):
        frame = stack[-1] if stack else None
        if token.group("note") and frame:
            frame["note"] = True
        elif token.group("prop") and frame:
            frame["title"] = PROP.match(token.group("prop")).groups()
        elif token.group("choice") and frame:
            frame["choice"] = True
        elif token.group("typed") or token.group("open"):
            stack.append({"type": token.group("typed"), "title": None, "choice": False, "note": False})
        elif token.group("close") and stack:
            title = shown_title(stack.pop(), rows)
            if title is not None:
                found.add(title)
    return found


def page_titles(page_type, files, by_type, rows):
    titles = set()
    seen = set()
    waiting = [page_type]
    while waiting:
        for path in by_type.get(waiting.pop(), []):
            if path in seen:
                continue
            seen.add(path)
            titles |= titles_in(files[path], rows)
            waiting.extend(USED_TYPE.findall(files[path]))
    return titles


def sections():
    app = APP.read_text()
    page_types = dict(PAGE_COMPONENT.findall(app))
    return [
        (key, name, page_types.get(component))
        for key, name, component in SECTION.findall(app)
    ]


def problems_with(index, pages):
    problems = []
    named = {key: name for key, name, _ in pages}
    seen_pages = set()
    listed = {key: set() for key in named}
    for entry in index:
        key, title = entry.get("page"), entry.get("title")
        words = entry.get("words", [])
        if key not in named:
            problems.append(f"index: {title!r} names no page {key!r}")
            continue
        if not isinstance(words, list) or not all(isinstance(word, str) for word in words):
            problems.append(f"index: {key} {title!r}: words must be a list of strings")
        needs = entry.get("needs")
        if key in seen_pages and needs is not None:
            problems.append(f"index: {key} {title!r}: only a page's first entry has needs")
        if needs is not None and not isinstance(needs, str):
            problems.append(f"index: {key}: needs must name a state topic")
        if key not in seen_pages:
            seen_pages.add(key)
            if title != named[key]:
                problems.append(f"index: {key}'s first entry must be the page, {named[key]!r}")
            continue
        listed[key].add(title)
    for key, name, titles in pages_with_titles(pages):
        if key not in seen_pages:
            problems.append(f"index: no entry for the page {key} ({name!r})")
        for title in sorted(titles - listed[key] - {name}):
            problems.append(f"index: {key} has {title!r}, missing from the index")
        for title in sorted(listed[key] - titles):
            problems.append(f"index: {key} {title!r} is on no row or header of the page")
    return problems


def pages_with_titles(pages):
    files = qml_files()
    rows = row_types(files)
    by_type = page_files(files)
    for key, name, page_type in pages:
        yield key, name, page_titles(page_type, files, by_type, rows) if page_type else set()


def main():
    try:
        index = json.loads(INDEX.read_text())
    except (OSError, json.JSONDecodeError) as error:
        print(f"{INDEX}: {error}")
        return 1
    problems = problems_with(index, sections())
    for problem in problems:
        print(problem)
    return 1 if problems else 0


if __name__ == "__main__":
    sys.exit(main())
