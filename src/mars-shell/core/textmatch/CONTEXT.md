# mars-textmatch

Scores typed words against a candidate's fields, for the launcher and the Store. The launcher's
results are pinned by `goldens/launcher.jsonl` (`text_score` and `best`, recorded from the old
Python shell), so `lower`, `split` and the tiers follow Python's `str.lower`, `str.split` and
`str.isalnum`; `split` keeps its own copy of the daemon's `util::py` whitespace rule.

- Tiers per word, best first: the whole text, its start, a word's start, initials (from two
  letters, "vsc" → Visual Studio Code), anywhere inside, scattered letters, a typo. A query's
  score is the mean of its words' best weighted field scores; a word that matches no field
  drops the candidate.
- Scattered letters and typos are tried only in the first field (the name), and only when the
  caller asks. Scattered letters start from the first word start that fits, which is why "fire"
  doesn't match "libreoffice writer".
- Typos are the last tier, scored below scattered letters, so a candidate that matches without
  one keeps exactly its score. Allowed: none under 4 letters, 1 up to 7, 2 from 8 (optimal
  string alignment: a swap of two neighbours is one typo), measured against the start of each
  word, so an unfinished word with a typo still finds it ("fierf" → firefox).
- The first letter must be right. Without that rule a 4-letter word matched every word starting
  with its last three letters ("gimo" → "imo…"), and the rule skips the distance work for most
  of the Store's ~15k names on every key press. Words over 32 letters get no typos, so the
  distance rows live on the stack.
