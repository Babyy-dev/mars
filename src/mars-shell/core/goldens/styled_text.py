from mars_shell.panels.inbox import look

SPANS = {
    look.MONO: ("code", ""),
    '<span alpha="45%">': ("font", ' color="#73808080"'),
    '<span underline="none" weight="600">': ("b", ""),
}


def styled(pango: str) -> str:
    out, open_spans, after_space = [], [], True
    i = 0
    while i < len(pango):
        c = pango[i]
        if c == "<":
            end = pango.index(">", i) + 1
            tag = pango[i:end]
            if tag.startswith("<span"):
                name, attrs = SPANS[tag]
                open_spans.append(name)
                out.append(f"<{name}{attrs}>")
            elif tag == "</span>":
                out.append(f"</{open_spans.pop()}>")
            else:
                out.append(tag)
            i = end
            continue
        if c == "&":
            end = pango.index(";", i) + 1
            out.append(pango[i:end])
            after_space = False
            i = end
            continue
        if c == "\n":
            out.append("<br>")
            after_space = True
        elif c.isspace():
            out.append(" " if c == " " and not after_space else f"&#x{ord(c):x};")
            after_space = True
        else:
            out.append(c)
            after_space = False
        i += 1
    return "".join(out)
