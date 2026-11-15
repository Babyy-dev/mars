#!/usr/bin/env python3
"""Record the media lookups' answers ONCE, from the network, by running today's Python
lookups (find_lyrics: SponsorBlock, LRCLIB, NetEase) for a handful of well-known tracks.
About two dozen requests, as the live shell makes when these play.

    python3 -I goldens/record_media_http.py     (from core/; writes daemon/tests/fixtures/http)
"""

import shutil
import sys
import tempfile
import warnings
from pathlib import Path

HERE = Path(__file__).resolve().parent
sys.path.insert(0, str(HERE.parents[2] / "mars-legacy"))
sys.path.insert(0, str(HERE))
warnings.simplefilter("ignore")

from mars_shell.panels.media import lyrics, sponsorblock
import media_http
from media_tracks import TRACKS

TMP = Path(tempfile.mkdtemp())
lyrics.LYRICS = TMP / "lyrics"
sponsorblock.NON_MUSIC = TMP / "nonmusic"
media_http.FIXTURES.mkdir(parents=True, exist_ok=True)
media_http.patch(record=True)
for info in TRACKS:
    found, cuts = lyrics.find_lyrics(dict(info))
    kind = "none" if not found else next(iter(found))
    print(f"{info['title'][:50]:50}  {kind:7} words={bool(found and found.get('words'))} cuts={cuts}")
shutil.rmtree(TMP)
print(f"{len(media_http.REQUESTS)} requests")
