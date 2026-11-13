"""Subprocess helpers: clean env for children, and kill whatever is still running on exit."""

import os
import subprocess
import threading

# The launcher preloads gtk4-layer-shell and points PYTHONPATH at us; nothing we spawn should
# inherit either (a browser started from a link would hand them to everything it runs).
CHILD_ENV = {k: v for k, v in os.environ.items() if k not in ("LD_PRELOAD", "PYTHONPATH")}

_running: set[subprocess.Popen] = set()
_lock = threading.Lock()


def run(cmd: list[str], data: bytes | None = None, timeout: float | None = None,
        env: dict[str, str] | None = None) -> subprocess.CompletedProcess:
    """Like subprocess.run(capture_output=True), but killable via kill_all(). env adds to CHILD_ENV."""
    proc = subprocess.Popen(
        cmd,
        stdin=subprocess.PIPE if data is not None else subprocess.DEVNULL,
        stdout=subprocess.PIPE,
        stderr=subprocess.PIPE,
        env={**CHILD_ENV, **(env or {})},
    )
    with _lock:
        _running.add(proc)
    try:
        out, err = proc.communicate(data, timeout=timeout)
    except subprocess.TimeoutExpired:
        proc.kill()
        proc.communicate()
        raise
    finally:
        with _lock:
            _running.discard(proc)
    return subprocess.CompletedProcess(cmd, proc.returncode, out, err)


def spawn(cmd: list[str], data: bytes | None = None) -> None:
    """Fire and forget (wl-copy, the browser): detached, outlives us."""
    proc = subprocess.Popen(
        cmd,
        stdin=subprocess.PIPE if data is not None else subprocess.DEVNULL,
        stdout=subprocess.DEVNULL,
        stderr=subprocess.DEVNULL,
        env=CHILD_ENV,
        start_new_session=True,
    )
    if data is not None:
        proc.stdin.write(data)
        proc.stdin.close()


def background(fn, *args) -> None:
    threading.Thread(target=fn, args=args, daemon=True).start()


def kill_all() -> None:
    with _lock:
        for proc in _running:
            proc.kill()
