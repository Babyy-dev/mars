"""A session's last step, in a few words, from its transcript line. No GTK.

Said the way Claude words its own commands ("Run the tests", "Edit panel.py"), so a
command's own description and the rest read alike; a question is the question."""

import json
import os
import re

from .text import first_line


def last_step(line: bytes) -> str | None:
    try:
        d = json.loads(line)
    except ValueError:
        return None
    for part in reversed((d.get("message") or {}).get("content") or []):
        if isinstance(part, dict) and part.get("type") == "tool_use":
            return describe(str(part.get("name") or ""), part.get("input") or {})
    return None


def describe(tool: str, inp: dict) -> str:
    """A step in a few words, said the way Claude words its commands ("Run the tests")."""
    def file(key="file_path"):
        return os.path.basename(str(inp.get(key) or "").rstrip("/")) or "a file"
    def text(key, most):
        return first_line(str(inp.get(key) or ""), most)
    if tool == "Bash":
        return text("description", 70) or "Run " + text("command", 40)
    if tool in ("Edit", "MultiEdit"):
        return f"Edit {file()}"
    if tool == "NotebookEdit":
        return f"Edit {file('notebook_path')}"
    if tool == "Write":
        return f"Write {file()}"
    if tool == "Read":
        return f"Read {file()}"
    if tool in ("Grep", "Glob"):
        return f"Search for {text('pattern', 30)}"
    if tool == "WebFetch":
        host = re.sub(r"^https?://(www\.)?", "", str(inp.get("url") or "")).split("/", 1)[0]
        return f"Read {host}" if host else "Read a page"
    if tool == "WebSearch":
        return f"Search the web for {text('query', 40)}"
    if tool in ("Agent", "Task"):
        return "Agent: " + (text("description", 50) or "working")
    if tool == "AskUserQuestion":
        qs = inp.get("questions") or []
        q = qs[0].get("question") if qs and isinstance(qs[0], dict) else ""
        return first_line(str(q or "a question"), 90)
    if tool == "ExitPlanMode":
        return "approve its plan"
    if tool in ("TodoWrite", "TaskCreate", "TaskUpdate"):
        return "Plan the next steps"
    if tool == "Skill":
        return f"Use the {inp['skill']} skill" if inp.get("skill") else "Use a skill"
    if tool.startswith("mcp__"):
        parts = tool.split("__")
        return f"Use {parts[1].replace('_', ' ')}" + (f": {parts[2].replace('_', ' ')}" if len(parts) > 2 else "")
    return f"Use {tool}" if tool else ""
