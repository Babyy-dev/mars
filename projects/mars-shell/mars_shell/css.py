"""Scope a panel's CSS to its own window.

Every panel was written as its own app, so they all style `.main`, `window`, `*`, and so
on, globally. In one process those would collide, so the host rewrites each panel's CSS
before loading it:
  - `window...` becomes `window.mars-<name>...`; every other selector gets
    `window.mars-<name> ` in front of it
  - `@keyframes x` becomes `@keyframes <name>-x`, and animations that use it follow
  - `@define-color` and `@import` pass through unchanged
GTK CSS has no nesting, so a flat scan over the rules is enough.
"""

import re

COMMENT = re.compile(r"/\*.*?\*/", re.S)
ANIMATION = re.compile(r"(animation(?:-name)?\s*:)([^;}]*)")


def scope(css: str, name: str) -> str:
    root = f"window.mars-{name}"
    css = COMMENT.sub("", css)
    renamed = {k: f"{name}-{k}" for k in re.findall(r"@keyframes\s+([\w-]+)", css)}
    out = []
    pos, n = 0, len(css)
    while True:
        while pos < n and css[pos].isspace():
            pos += 1
        if pos >= n:
            break
        if css.startswith(("@define-color", "@import"), pos):
            end = css.index(";", pos) + 1
            out.append(css[pos:end])
            pos = end
            continue
        brace = css.index("{", pos)
        close = matching(css, brace)
        head, body = css[pos:brace].strip(), css[brace:close + 1]
        pos = close + 1
        if head.startswith("@keyframes"):
            out.append(f"@keyframes {renamed[head.split()[1]]} {body}")
            continue
        selectors = ", ".join(scope_selector(s.strip(), root) for s in head.split(",") if s.strip())
        out.append(f"{selectors} {rename_animations(body, renamed)}")
    return "\n".join(out)


def scope_selector(selector: str, root: str) -> str:
    if selector == "window" or (selector.startswith("window") and not selector[6].isalnum()
                                and selector[6] not in "-_"):
        return root + selector[len("window"):]
    return f"{root} {selector}"


def rename_animations(body: str, renamed: dict) -> str:
    if not renamed:
        return body

    def sub(m):
        value = m.group(2)
        for old, new in renamed.items():
            value = re.sub(rf"(?<![\w-]){re.escape(old)}(?![\w-])", new, value)
        return m.group(1) + value

    return ANIMATION.sub(sub, body)


def matching(css: str, open_at: int) -> int:
    """Index of the } that closes the { at open_at."""
    depth = 0
    for i in range(open_at, len(css)):
        if css[i] == "{":
            depth += 1
        elif css[i] == "}":
            depth -= 1
            if depth == 0:
                return i
    raise ValueError("unbalanced braces in CSS")
