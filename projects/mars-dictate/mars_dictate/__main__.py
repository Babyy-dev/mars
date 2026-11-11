"""mars-dictate daemon | file WAV... | cases | prepare | words [add HEARD MEANT | forget HEARD]
| snippets [add PHRASE TEXT | forget PHRASE]
(start/stop/cancel: bin/mars-dictate)"""
import sys
import time
import wave
from pathlib import Path

import numpy as np


def read_wav(path):
    with wave.open(str(path)) as w:
        if w.getsampwidth() != 2:
            raise SystemExit(f"{path}: only 16-bit WAV")
        audio = np.frombuffer(w.readframes(w.getnframes()), np.int16).astype(np.float32) / 32768
        audio = audio.reshape(-1, w.getnchannels()).mean(1)
        rate = w.getframerate()
    if rate != 16000:  # linear is enough for test clips; the mic records at 16 kHz already
        n = int(len(audio) * 16000 / rate)
        audio = np.interp(np.linspace(0, len(audio) - 1, n), np.arange(len(audio)), audio).astype(np.float32)
    return audio


def load():
    import openvino as ov
    from .asr import Transcriber
    from .cleanup import Cleaner
    from .paths import CACHE

    core = ov.Core()
    core.set_property({"CACHE_DIR": str(CACHE)})
    asr = Transcriber(core)
    asr.warm()
    cleaner = Cleaner()
    cleaner.warm()
    return asr, cleaner


def files(paths, speed=3.0):
    """Each file through the live path, as if spoken SPEED times faster than real time."""
    import threading
    from types import SimpleNamespace
    from .audio import FileRecorder
    from .session import Session

    asr, cleaner = load()
    models = SimpleNamespace(asr=asr, get_cleaner=lambda: cleaner, ready=threading.Event(), error=None)
    models.ready.set()
    for path in paths:
        audio = read_wav(path)
        seen = []
        session = Session(models, FileRecorder(audio, speed), on_live=lambda s: seen.append(s.live()))
        while session.rec.samples() < len(audio):
            time.sleep(0.02)
        t = time.monotonic()
        summary = session.finish()
        text = session.live()
        print(f"{path} ({len(audio) / 16000:.1f} s): {summary}; done {1000 * (time.monotonic() - t):.0f} ms after key up")
        for live in seen[:: max(1, len(seen) // 4)]:
            print(f"  live: {live}")
        print(f"  typed: {text}")


def words(text):
    import re
    return re.findall(r"[a-z0-9']+", text.lower())


def cases():
    """tests/cases.txt: each "said:" must come out with the same words as its "want:"
    (punctuation and capitals aside)."""
    from .cleanup import Cleaner, clean

    pairs, said = [], None
    for line in open(Path(__file__).parent.parent / "tests/cases.txt", encoding="utf-8"):
        if line.startswith("said:"):
            said = line[5:].strip()
        elif line.startswith("want:"):
            pairs.append((said, line[5:].strip().replace("\\n", "\n")))
    cleaner = Cleaner()
    cleaner.warm()
    failed = 0
    for said, want in pairs:
        got, how = clean(said, lambda: cleaner)
        ok = words(got) == words(want)
        failed += not ok
        print(f"{'ok  ' if ok else 'FAIL'} {said}\n     → {got!r} ({how})" + ("" if ok else f"\n     want {want!r}"))
    print(f"\n{len(pairs) - failed}/{len(pairs)} right")
    return 1 if failed else 0


def word_list(args):
    """The personal word list (words.py): show it, add to it, take from it."""
    from . import words
    if args[:1] == ["add"] and len(args) == 3:
        words.add(args[1], args[2])
        print(f"“{args[1]}” is written “{args[2]}” from now on")
    elif args[:1] == ["forget"] and len(args) == 2:
        if not words.forget(args[1]):
            print(f"not in the list: {args[1]}", file=sys.stderr)
            return 1
    elif args:
        print(__doc__, file=sys.stderr)
        return 2
    else:
        for heard, meant in words.entries():
            print(f"{heard}  →  {meant}")
        print(f"({words.FILE})")
    return 0


def snippet_list(args):
    """Snippets (snippets.py): show them, add one, take one away."""
    from . import snippets
    if args[:1] == ["add"] and len(args) == 3:
        snippets.add(args[1], args[2].replace("\\n", "\n"))
        print(f"say “{args[1]}” on its own and that text goes in")
    elif args[:1] == ["forget"] and len(args) == 2:
        if not snippets.forget(args[1]):
            print(f"no snippet: {args[1]}", file=sys.stderr)
            return 1
    elif args:
        print(__doc__, file=sys.stderr)
        return 2
    else:
        for phrase, text in sorted(snippets.entries().items()):
            print(f"{phrase}  →  {text}")
        print(f"({snippets.FILE})")
    return 0


def main():
    cmd, args = (sys.argv[1], sys.argv[2:]) if len(sys.argv) > 1 else ("", [])
    if cmd == "daemon":
        from .daemon import run
        return run()
    if cmd == "file" and args:
        return files(args)
    if cmd == "cases":
        return cases()
    if cmd == "words":
        return word_list(args)
    if cmd == "snippets":
        return snippet_list(args)
    if cmd == "prepare":  # install.sh: compile both models once, so the cache is filled
        t = time.monotonic()
        load()
        print(f"compiled and warmed in {time.monotonic() - t:.0f} s")
        return 0
    print(__doc__, file=sys.stderr)
    return 2


if __name__ == "__main__":
    sys.exit(main())
