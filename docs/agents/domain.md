# Domain docs

How agents read and keep this repo's glossaries and decision records.

## Before exploring, read these

- **`GLOSSARY-MAP.md`** at the repo root: it lists one `GLOSSARY.md` per project. Read each one
  relevant to the topic.
- **`docs/adr/`** for decisions across projects, and **`src/<project>/docs/adr/`** for the area
  you're about to work in.

If any of these don't exist yet, proceed silently. Don't flag their absence or create them up
front; they are written when a term or decision is actually settled.

## Layout

```
/
├── GLOSSARY-MAP.md
├── docs/adr/                  ← decisions across projects
└── src/
    ├── mars-shell/
    │   ├── GLOSSARY.md
    │   └── docs/adr/
    └── mars-link/
        ├── GLOSSARY.md
        └── docs/adr/
```

A project's first `GLOSSARY.md` also creates `GLOSSARY-MAP.md` (or adds its line to it). A term
used by several projects lives in the glossary of the project that owns the concept; the others
link to it.

`CONTEXT.md` files are code maps (what lives where), not glossaries. A glossary holds the words;
`CONTEXT.md` holds the structure. Never rename one into the other or merge them.

## Keep it current

When a session settles what a term means, or picks one word over its synonyms, add it to that
project's glossary right away, in the format of the `domain-modeling` skill. A glossary has no
implementation details.

## Use the glossary's words

When your output names a domain concept (a commit message, a plan, a hypothesis, a test name, a
UI label), use the term as the glossary defines it, not a synonym it lists under _Avoid_.

If the concept you need isn't in the glossary, either you're inventing language the project
doesn't use (reconsider) or there's a real gap (add it once it's settled).

## Flag ADR conflicts

If your output contradicts an ADR, say so instead of silently overriding it:

> _Contradicts ADR-0007 (one resident host), but worth reopening because…_
