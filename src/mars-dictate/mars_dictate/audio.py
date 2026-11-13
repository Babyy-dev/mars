"""Recording from the default microphone through pw-record, 16 kHz mono."""
import subprocess
import threading
import time

import numpy as np

RATE = 16000
CHUNK = 512  # samples: 32 ms, also how often the level updates


def mic_muted():
    try:
        out = subprocess.run(["wpctl", "get-volume", "@DEFAULT_AUDIO_SOURCE@"],
                             capture_output=True, text=True, timeout=1).stdout
    except (OSError, subprocess.TimeoutExpired):
        return False
    return "MUTED" in out


class Recorder:
    """Starts recording at once. audio() is everything so far, as float32."""

    def __init__(self, on_level=None):
        self.on_level = on_level
        self.started = time.monotonic()
        self.ended = None
        self.chunks = []
        self.count = 0
        self.proc = subprocess.Popen(
            ["pw-record", "--raw", "--rate", str(RATE), "--channels", "1", "--format", "s16",
             "--media-role", "Communication", "-P", "{ node.name = mars-dictate media.name = Dictation }", "-"],
            stdout=subprocess.PIPE, stderr=subprocess.DEVNULL)
        self.reader = threading.Thread(target=self._read, daemon=True)
        self.reader.start()

    def _read(self):
        while data := self.proc.stdout.read(CHUNK * 2):
            chunk = np.frombuffer(data, np.int16)
            self.chunks.append(chunk)
            self.count += len(chunk)
            if self.on_level:
                rms = float(np.sqrt(np.mean((chunk.astype(np.float32) / 32768) ** 2)))
                self.on_level(rms)

    def held(self):
        return (self.ended or time.monotonic()) - self.started

    def samples(self):
        return self.count

    def audio(self):
        chunks = list(self.chunks)
        if not chunks:
            return np.zeros(0, np.float32)
        return np.concatenate(chunks).astype(np.float32) / 32768

    def stop(self):
        self.ended = self.ended or time.monotonic()
        if self.proc.poll() is None:
            self.proc.terminate()
            self.proc.wait()
        self.reader.join()


class FileRecorder:
    """A recording from a file, coming in SPEED times faster than real time: for testing
    the live path (mars-dictate file)."""

    def __init__(self, audio, speed=1.0):
        self.all, self.speed = audio, speed
        self.started = time.monotonic()
        self.stopped = False

    def held(self):
        return time.monotonic() - self.started

    def samples(self):
        if self.stopped:
            return len(self.all)
        return min(len(self.all), int(self.held() * RATE * self.speed))

    def audio(self):
        return self.all[: self.samples()]

    def stop(self):
        self.stopped = True
