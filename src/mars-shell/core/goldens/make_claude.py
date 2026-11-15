#!/usr/bin/env python3
import importlib
import json
import os
import random
import sys
import tempfile
from pathlib import Path

HERE = Path(__file__).resolve().parent
sys.path.insert(0, str(HERE.parents[2] / "mars-legacy"))

sessions = importlib.import_module("mars_shell.panels.claude.sessions")
steps = importlib.import_module("mars_shell.panels.claude.steps")
text = importlib.import_module("mars_shell.panels.claude.text")

rng = random.Random(20261114)


def compact(d):
    """A transcript line as Claude Code writes it: compact JSON."""
    return json.dumps(d, separators=(",", ":"), ensure_ascii=False)
out = []


def case(fn, inp, result):
    out.append({"fn": fn, "in": inp, "out": result})


ODD = ["", " ", "\t", "\n", "\x1c", "\x1f", "\xa0", "　", " ", "\x85", "é", "😀", "İ", "ß",
       "a", "b", "word", "Run", "—", "…", "́", "\r", "x" * 5]
LINES = [
    "", "one line", "  padded   words  ", "first\nsecond", "\nleading newline", "tab\there",
    "file\x1cseparator", "nbsp\xa0space", "ideographic　space", "line sep", "x" * 59, "x" * 60,
    "x" * 61, "word " * 20, "émoji 😀 " * 10, "ends with space at the cut " + "y" * 40,
    "İstanbul İstanbul İstanbul İstanbul İstanbul İstanbul İstanbul", "crlf\r\nnext",
]
for t in LINES:
    for most in (10, 30, 40, 60, 90):
        case("first_line", [t, most], text.first_line(t, most))
for _ in range(1500):
    t = "".join(rng.choice(ODD) for _ in range(rng.randint(0, 40)))
    most = rng.choice([5, 10, 30, 40, 60, 90])
    case("first_line", [t, most], text.first_line(t, most))


TOOLS = ["Bash", "Edit", "MultiEdit", "NotebookEdit", "Write", "Read", "Grep", "Glob", "WebFetch",
         "WebSearch", "Agent", "Task", "AskUserQuestion", "ExitPlanMode", "TodoWrite", "TaskCreate",
         "TaskUpdate", "Skill", "mcp__claude_ai__search_files", "mcp__a", "mcp__a__b__c", "mcp__",
         "mcp____x", "SomethingNew", "", "bash"]
VALUES = ["", "x", "run the tests", "/home/u/stow/src/panel.py", "/home/u/dir/", "/", "//", "a/b/",
          "https://www.example.com/a/b", "http://example.com", "https://docs.rs", "www.example.com/x",
          "ftp://x/y", "line one\nline two", "  spaced  out  ", "Ünïcode 😀 text", 0, 1, 42, -3, 1.5,
          2.0, True, False, None, "x" * 100, "\x1c\x1d", "Should I deploy this now?"]
KEYS = ["description", "command", "file_path", "notebook_path", "pattern", "url", "query", "skill",
        "questions"]
HAND = [
    ("Bash", {"description": "Run the tests", "command": "cargo test"}),
    ("Bash", {"command": "cargo test --release -p mars-core 2>&1 | tail -30 and a long tail"}),
    ("Bash", {}),
    ("Edit", {"file_path": "/home/u/x/panel.py"}),
    ("Edit", {"file_path": "/home/u/x/"}),
    ("Edit", {}),
    ("WebFetch", {"url": "https://www.anthropic.com/news/x"}),
    ("WebFetch", {"url": ""}),
    ("WebFetch", {"url": "https://"}),
    ("AskUserQuestion", {"questions": [{"question": "Which one?\nMore text"}]}),
    ("AskUserQuestion", {"questions": []}),
    ("AskUserQuestion", {"questions": ["not a dict"]}),
    ("AskUserQuestion", {"questions": "abc"}),
    ("AskUserQuestion", {"questions": [{"question": ""}]}),
    ("AskUserQuestion", {"questions": [{"question": 7}]}),
    ("Skill", {"skill": "animate"}),
    ("Skill", {"skill": ""}),
    ("Skill", {"skill": 3}),
    ("Agent", {"description": "Find the bug"}),
    ("Task", {}),
    ("Grep", {"pattern": "fn main\\(\\)"}),
]
for tool, inp in HAND:
    case("describe", [tool, inp], steps.describe(tool, inp))
for _ in range(1200):
    tool = rng.choice(TOOLS)
    inp = {k: rng.choice(VALUES) for k in rng.sample(KEYS, rng.randint(0, 4))}
    if "questions" in inp and rng.random() < 0.6:
        inp["questions"] = [{"question": rng.choice(VALUES)}]
    try:
        result = steps.describe(tool, inp)
    except Exception:
        continue
    case("describe", [tool, inp], result)


STEP_LINES = [
    {"type": "assistant", "message": {"content": [{"type": "text", "text": "hi"},
                                                  {"type": "tool_use", "name": "Read", "input": {"file_path": "/a/b.rs"}}]}},
    {"type": "assistant", "message": {"content": [{"type": "tool_use", "name": "Bash", "input": {"command": "ls"}},
                                                  {"type": "tool_use", "name": "Edit", "input": {"file_path": "x.py"}}]}},
    {"type": "assistant", "message": {"content": [{"type": "text", "text": "no tools"}]}},
    {"type": "assistant", "message": {"content": "a string"}},
    {"type": "assistant", "message": {}},
    {"type": "assistant", "message": None},
    {"type": "assistant"},
    {"type": "assistant", "message": {"content": [{"type": "tool_use"}]}},
    {"type": "assistant", "message": {"content": [{"type": "tool_use", "name": "Skill", "input": None}]}},
]
for d in STEP_LINES:
    line = compact(d)
    case("last_step", line, steps.last_step(line.encode()))
case("last_step", "not json", steps.last_step(b"not json"))


NOW = 1_800_000_000.0
for secs in [0, 0.5, 59.9, 60, 61, 3599, 3599.99, 3600, 7200, 86399, 86400, 86401, 172799, 172800,
             10 * 86400, -5] + [rng.uniform(0, 30 * 86400) for _ in range(300)]:
    case("ago", [NOW - secs, NOW], sessions.ago(NOW - secs, NOW))

DOINGS = ["", "Run the tests", "Édit x", "İstanbul trip", "approve its plan", "a", "Which one?"]
for _ in range(700):
    started = NOW - rng.choice([10, 100, 4000, 90000, 200000])
    since = started + rng.choice([0, 1, 1.99, 2, 5, 50, 3000])
    d = {"pid": rng.randint(2, 99999), "startedAt": started * 1000,
         "statusUpdatedAt": since * 1000,
         "status": rng.choice(["busy", "waiting", "idle", "idle", "weird", None]),
         "waitingFor": rng.choice(["permission prompt", "input needed", "", None])}
    s = sessions.Session(d)
    s.unseen = rng.random() < 0.4
    now = since + rng.choice([0, 30, 59, 60, 61, 3600, 90000, rng.uniform(0, 200000)])
    doing = rng.choice(DOINGS)
    timed = rng.random() < 0.7
    case("state_text", {"session": d, "unseen": s.unseen, "now": now, "doing": doing, "timed": timed},
         sessions.state_text(s, now, doing, timed))


def recipe_bytes(r):
    """The file: `before`, `filler` repeated, then `lines` (exact text, so both sides build
    the same bytes, and big files stay small in the goldens)."""
    before = "".join(l + "\n" for l in r.get("before", [])).encode()
    head = (r["filler"] + "\n").encode() * r["filler_lines"]
    return before + head + "".join(l + "\n" for l in r["lines"]).encode()


T = {"type": "user", "message": {"content": "hello"}}
TR = {"type": "user", "message": {"content": [{"type": "tool_result"}]}}
A = lambda name, inp: {"type": "assistant", "message": {"content": [{"type": "tool_use", "name": name, "input": inp}]}}
SIDE = {"type": "assistant", "isSidechain": True, "message": {"content": [{"type": "tool_use", "name": "Read", "input": {"file_path": "side.txt"}}]}}
TAILS = [
    [],
    [{"type": "ai-title", "aiTitle": "Old"}, {"type": "ai-title", "aiTitle": "New"}],
    [{"type": "custom-title", "customTitle": "Mine"}, {"type": "ai-title", "aiTitle": "Claude's"}],
    [{"type": "custom-title", "customTitle": ""}, {"type": "ai-title", "aiTitle": "Claude's"}],
    [{"type": "last-prompt", "lastPrompt": "fix it"}, T, A("Bash", {"description": "Run the tests"})],
    [A("Bash", {"command": "ls"}), T],
    [A("Edit", {"file_path": "/x/a.py"}), TR],
    [A("Edit", {"file_path": "/x/a.py"}), SIDE],
    [{"type": "ai-title", "aiTitle": "T"}, {"type": "last-prompt", "lastPrompt": "p"},
     {"type": "custom-title", "customTitle": "C"}, A("Grep", {"pattern": "x"})],
]
recipes = [{"filler_lines": 0, "filler": "", "lines": [compact(l) for l in t]} for t in TAILS]
filler = compact({"type": "progress", "data": "z" * 200})
recipes.append({"filler_lines": 2000, "filler": filler, "lines": [compact(l) for l in TAILS[4]]})
recipes.append({"before": [compact({"type": "ai-title", "aiTitle": "Far"})], "filler_lines": 2000, "filler": filler, "lines": []})
exact = compact({"type": "ai-title", "aiTitle": "Exact"})
rest = 256 * 1024 - len(exact) - 1
recipes.append({"before": [exact], "filler_lines": rest // 1024, "filler": "p" * 1023,
                "lines": ["p" * (rest % 1024 - 1)] if rest % 1024 else []})
with tempfile.TemporaryDirectory() as tmp:
    for r in recipes:
        p = Path(tmp) / "t.jsonl"
        p.write_bytes(recipe_bytes(r))
        case("tail", r, sessions.read_tail(p))


for _ in range(150):
    ds = []
    for i in range(rng.randint(1, 7)):
        since = NOW - rng.choice([1, 100, 100, 5000, 9000])
        ds.append({"d": {"pid": 1000 + i, "sessionId": f"s{i}", "startedAt": (since - 50) * 1000,
                         "statusUpdatedAt": since * 1000,
                         "status": rng.choice(["busy", "waiting", "idle"])},
                   "unseen": rng.random() < 0.3})
    ss = []
    for x in ds:
        s = sessions.Session(x["d"])
        s.unseen = x["unseen"]
        ss.append(s)
    case("order", ds, [s.pid for s in sorted(ss, key=sessions.Session.key)])

target = HERE / "claude.jsonl"
with open(target, "w") as f:
    for c in out:
        f.write(json.dumps(c, ensure_ascii=False, separators=(",", ":")) + "\n")
print(f"{len(out)} cases -> {target}", file=sys.stderr)
