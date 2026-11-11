"""Hearing for another program: the words in a recording and when each was sung or said.
mars-shell's lyrics auto-sync asks the daemon (daemon.py, "hear ID PATH" on its socket)
and gets them back as a datagram: {"id": ID, "words": [[start s, end s, word], ...]}, or
{"id": ID, "error": "..."}. PATH: raw float32 mono at 16 kHz (the file is the caller's).
It's the dictation's own speech to text, already loaded: no second copy of the model.
"""
import numpy as np

# A recording longer than WINDOW is heard in overlapping windows of that length, each
# keeping only its middle, so no word is cut at an edge. 20 s: one input length for the GPU.
WINDOW, STRIDE = 20.0, 15.0


def hear_file(asr, path: str) -> list:
    return words_in(asr, np.fromfile(path, np.float32))


def words_in(asr, audio) -> list:
    from .asr import FRAME_S, RATE
    out, start, n = [], 0.0, len(audio)
    margin = (WINDOW - STRIDE) / 2
    while True:
        last = (start + WINDOW) * RATE >= n
        ids, frames, _ = asr.tokens(audio[int(start * RATE): int((start + WINDOW) * RATE)])
        lo, hi = (0 if start == 0 else margin), (WINDOW if last else WINDOW - margin)
        word = None
        for i, frame in zip(ids, frames):
            piece = asr.vocab[i]
            if piece.startswith("<|"):
                continue
            t = start + frame * FRAME_S
            if piece.startswith(" ") or word is None:  # a piece starting with a space starts a word
                if word and lo <= word[0] - start < hi:
                    out.append(word)
                word = [round(t, 2), round(t + FRAME_S, 2), piece.strip()]
            else:
                word[1], word[2] = round(t + FRAME_S, 2), word[2] + piece
        if word and lo <= word[0] - start < hi:
            out.append(word)
        if last:
            return out
        start += STRIDE
