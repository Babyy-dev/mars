---
name: domain-modeling
description: Read and keep this repo's glossaries (src/<project>/GLOSSARY.md, listed in GLOSSARY-MAP.md) and decision records (docs/adr/). Use when a session settles what a word means, picks one word over another, writes or edits a GLOSSARY.md or an ADR, or makes a hard-to-reverse decision.
---

# Domain modeling

A project's glossary holds the words it uses for its own concepts. A decision record (ADR)
holds a hard-to-reverse choice and the reason for it. Both are written while the work happens,
not afterwards.

## Where they live

```
/
├── GLOSSARY-MAP.md            every project's glossary, and how the projects connect
├── docs/adr/                  decisions that cross projects
└── src/
    ├── mars-shell/
    │   ├── GLOSSARY.md
    │   └── docs/adr/          decisions inside one project
    └── mars-link/
        ├── GLOSSARY.md
        └── docs/adr/
```

- Each project under `src/` gets its own `GLOSSARY.md`; there is never one at the root. The
  first glossary in a project adds its line to `GLOSSARY-MAP.md`, creating the map if needed.
- A word shared by several projects is defined once, by the project that owns the concept; the
  others link there.
- A file is created when its first entry is, not before. If none exist yet, carry on without
  mentioning it.
- `CONTEXT.md` maps code (what lives where). A glossary defines words. Keep them apart.

## Glossary entries

```md
# mars-link

Pairs phones and tablets with the laptop and moves files, audio and the pointer between them.

## Words

**Device**:
A phone or tablet paired with this laptop.
_Avoid_: client, peer, phone (when tablets count too)
```

- One word per concept. The losing synonyms go under _Avoid_.
- Say what the thing is in a sentence or two, not how the code handles it.
- Only words that mean something particular here. General programming words stay out.
- Group words under subheadings once a glossary grows clusters.

`GLOSSARY-MAP.md` is a list of links, one line per project saying what it covers, followed by
how the projects depend on each other.

## Decision records

A file in the right `docs/adr/`, numbered one past the highest there: `0003-one-resident-host.md`.
A title and a short paragraph are enough: the situation, what was chosen, and why. Add the
alternatives that lost only when someone would otherwise propose them again, and a status
(`accepted`, `superseded by 0007`) once a decision has been revisited.

Write one only when the choice is costly to undo, a future reader would find it odd without the
reason, and there was a real alternative that lost.

## In every session

- Name things with the glossary's word, in code, commit messages, plans, test names and UI
  text. A word listed under _Avoid_ is a sign to stop and use the defined one.
- Needing a concept the glossary lacks means either the language is being invented (rethink it)
  or there is a gap (add the word once it is agreed).
- When the work goes against a decision record, say so openly, with the reason it should be
  reopened, rather than working around it.

## While a design is talked through

- When a word is used differently from its glossary entry, point at the difference and ask
  which meaning is intended.
- When one word could mean two things, offer two precise words and ask which is meant.
- Walk through a specific case or two at the edge of a concept until its boundary is clear.
- When a claim about how something works can be checked in the code, check it, and say if the
  code disagrees.
- Add each word to the glossary as soon as it is agreed.
