"""The emoji picker (Super+.): a popover that types the emoji where you're typing.

  type            search names and tags (all words must match)
  ← → ↑ ↓         move              Enter / click        type it, close
  PgUp/PgDn       jump              Shift+Enter / ⇧click  copy it instead
  Tab / ⇧Tab      next / prev tab   Ctrl+Enter / ⌃click   add to a set, keep picking;
  Ctrl+T, right-click or long-press:  skin tones              Enter then types the whole set
  Backspace (empty search): drop the last one from the set    Esc / click outside: close
  Ctrl+K: Emoji Kitchen, mix it with another into a sticker

It lives in mars-shell, built and warmed up at startup (host.PRELOAD), so Super+. shows
it in a frame. It opens under the text caret, like Windows' Win+. panel: `hyprctl
marscaret` (projects/mars-caret) knows where it is for apps that report it (GTK, Qt,
Firefox/Zen, Ghostty, Electron with --enable-wayland-ime); otherwise next to the mouse
pointer when it's over the focused window, else centered on that window. It grows out of
the caret on the shared spring (Presence), the same entrance as every other panel.

Enter types it through mars-caret, the input method (`commit_string`, which the app's
text field takes as plain UTF-8), else with `wtype`; either way the clipboard is left
alone (unlike Ctrl+V pasting). Not `wtype` first: Chromium/Electron keep a key's text as
one UTF-16 unit, so an emoji above U+FFFF (most) arrives cut to a private-use character.
Usage counts (for Frequently Used) and each emoji's skin tone live in
~/.local/state/mars/emoji.json.

Emoji data is mars/.local/share/mars/data/emoji.tsv, built from OpenMoji's openmoji.csv
(Unicode CLDR names and tags) and trimmed to what the installed Noto Color Emoji draws:
  mars-emoji --build-data path/to/openmoji.csv
(emote ships a copy at /usr/lib/python3.*/site-packages/emote/static/emojis.csv)

data.py (no GTK), place.py (where it opens), style.py (sizes, CSS), panel.py (the card,
keys, output), grid.py (rows, selection, tones), kitchen.py (stickers).
"""
