#!/usr/bin/env python3
"""Side by side for audio (INTERFACE.md 7.3): a core's audio module against today's Python
(audio_probe.py), both strictly reading PipeWire.

    python3 -I sidebyside/compare_audio.py [SECONDS] [EVERY_S]   this machine's PipeWire (defaults 60, 5)
    python3 -I sidebyside/compare_audio.py --private              a private PipeWire, driven through changes

The core is a test-profile one in a directory of its own (`--modules audio --observe`), so
it never meets a dev core someone else runs. Each time the probe prints (or after each step
in --private), the core is sampled with `mars-core-ctl --dir`, put in the probe's terms, and
every field that differs is printed with both values.

--private starts a PipeWire of its own (a socket in $XDG_RUNTIME_DIR/mars-pwcmp, no
devices: null sinks and a source, the "default" metadata) and changes it step by step with
pw-cli, pw-metadata and pw-cat: unequal channel volumes, mutes, defaults moved, named in
the wrong key, removed, a stream playing and stopping. Nothing touches the session's
PipeWire. Everything started is stopped at the end.
"""

import json
import os
import shutil
import signal
import subprocess
import sys
import tempfile
import threading
import time
import wave
from pathlib import Path

HERE = Path(__file__).resolve().parent
BIN = Path(os.environ.get("MARS_CORE_BIN") or Path.home() / ".cache/mars/core-target/release")
PRIVATE_CONF = """
context.properties = { core.daemon = true core.name = pipewire-0 support.dbus = false }
context.spa-libs = { audio.convert.* = audioconvert/libspa-audioconvert audio.adapt = audioconvert/libspa-audioconvert
                     support.* = support/libspa-support }
context.modules = [
  { name = libpipewire-module-protocol-native } { name = libpipewire-module-metadata }
  { name = libpipewire-module-spa-node-factory } { name = libpipewire-module-client-node }
  { name = libpipewire-module-access args = { } } { name = libpipewire-module-adapter }
  { name = libpipewire-module-link-factory }
]
context.objects = [
  { factory = metadata args = { metadata.name = default } }
  { factory = spa-node-factory args = { factory.name = support.node.driver node.name = Dummy-Driver priority.driver = 20000 } }
  { factory = adapter args = { factory.name = support.null-audio-sink node.name = cmp_sink_a node.description = "Desk Speakers"
      media.class = Audio/Sink audio.position = [ FL FR ]
      adapter.auto-port-config = { mode = dsp monitor = false control = false position = preserve } } }
  { factory = adapter args = { factory.name = support.null-audio-sink node.name = cmp_sink_b node.description = "Desk Speakers"
      media.class = Audio/Sink audio.position = [ FL FR ] node.link-group = fx } }
  { factory = adapter args = { factory.name = support.null-audio-sink node.name = cmp_sink_c node.nick = "Third"
      media.class = Audio/Sink audio.position = [ FL FR RL RR ] } }
  { factory = adapter args = { factory.name = support.null-audio-sink node.name = cmp_mic node.description = "Desk Mic"
      media.class = Audio/Source audio.position = [ MONO ] } }
  { factory = adapter args = { factory.name = support.null-audio-sink node.name = cmp_virtual node.description = "Virtual Mic"
      media.class = Audio/Source/Virtual audio.position = [ FL FR ] } }
]
"""


def ctl(d, *args):
    out = subprocess.run([str(BIN / "mars-core-ctl"), "--dir", str(d), *args], capture_output=True, text=True, timeout=5)
    if out.returncode != 0:
        raise RuntimeError(f"mars-core-ctl {' '.join(args)}: {out.stderr.strip()}")
    return json.loads(out.stdout)


def start_core(d, env):
    log = open(d / "core.log", "w")
    core = subprocess.Popen([str(BIN / "mars-core"), "--profile", "test", "--dir", str(d), "--modules", "audio", "--observe"],
                            env=dict(env, MARS_CORE_LOG="info"), stdin=subprocess.DEVNULL, stdout=log, stderr=log)
    for _ in range(100):
        try:
            if ctl(d, "snap", "audio").get("ready"):
                return core
        except (RuntimeError, ValueError):
            pass
        time.sleep(0.05)
    return core


def core_view(d):
    """The core's topics in the probe's terms."""
    s = ctl(d, "snap", "audio")
    out = {"ready": s.get("ready"), "missing": s.get("missing"), "bar": s.get("bar")}
    for kind in ("sink", "source"):
        lv = s.get(kind)
        out["default_" + kind] = lv["node"] if lv else None
        out["level_" + kind] = {"volume": lv["volume"], "muted": lv["muted"]} if lv else {"volume": 0.0, "muted": False}
        rows = ctl(d, "snap", f"audio.{kind}s")
        out[kind + "s"] = [{"id": r["node"], "label": r["label"], "icon": r["icon"], "check": r["check"]} for r in rows]
        out["current_" + kind] = lv["node"] if lv and lv["listed"] else None
        if lv and lv["listed"]:
            out["level_view_" + kind] = {"value": lv["percent"], "glyph": lv["glyph"], "tip": lv["tip"]}
    out["apps"] = [{"id": r["node"], "title": r["title"], "value": r["value"], "tooltip": r["detail"]}
                   for r in ctl(d, "snap", "audio.streams")]
    return out


def probe_view(p):
    out = {"ready": p["ready"], "missing": p["missing"], "bar": p["bar"]}
    for kind in ("sink", "source"):
        out["default_" + kind] = p["default_" + kind]
        out["level_" + kind] = p["level_" + kind]
        v = p["view"][kind]
        checks = {r["title"]: r["check"] for r in v["rows"]}
        out[kind + "s"] = [{"id": e["id"], "label": e["label"], "icon": e["icon"], "check": checks.get(e["label"])}
                           for e in p[kind + "s"]]
        out["current_" + kind] = v["current"]
        if v["current"] is not None:
            lv = v["level"]
            out["level_view_" + kind] = {"value": lv["value"], "glyph": lv["glyph"], "tip": lv["tip"]}
    out["apps"] = [{"id": r["id"], "title": r["title"], "value": r["value"], "tooltip": r["tooltip"]}
                   for r in p["view"]["apps"]["rows"]]
    return out


def diff(a, b, path=""):
    if isinstance(a, dict) and isinstance(b, dict):
        out = []
        for k in sorted(set(a) | set(b)):
            out += diff(a.get(k), b.get(k), f"{path}.{k}" if path else k)
        return out
    return [] if a == b else [(path, a, b)]


class Probe:
    def __init__(self, env, every):
        self.p = subprocess.Popen([sys.executable, "-I", str(HERE / "audio_probe.py"), str(every)], env=env,
                                  stdout=subprocess.PIPE, stderr=subprocess.DEVNULL, text=True)
        self.last, self.at = None, 0.0
        self.cond = threading.Condition()
        threading.Thread(target=self.read, daemon=True).start()

    def read(self):
        for line in self.p.stdout:
            with self.cond:
                self.last, self.at = json.loads(line), time.monotonic()
                self.cond.notify_all()

    def settled(self, quiet=0.4, timeout=5.0):
        """The latest sample once nothing new came for `quiet` s."""
        end = time.monotonic() + timeout
        while time.monotonic() < end:
            with self.cond:
                if self.last is not None and time.monotonic() - self.at >= quiet:
                    return self.last
            time.sleep(0.05)
        return self.last

    def stop(self):
        self.p.terminate()
        self.p.wait(timeout=5)


def compare(d, probe, label):
    p = probe.settled()
    if p is None or not p.get("ready"):
        print(f"{label}: the probe isn't ready")
        return 1
    pv = probe_view(p)
    diffs = diff(pv, core_view(d))
    for path, py, core in diffs:
        print(f"{label}: {path}\n    python {py!r}\n    core   {core!r}")
    if not diffs:
        print(f"{label}: equal (default sink {pv['default_sink']} at {pv['level_sink']['volume']:.4f}"
              f"{' muted' if pv['level_sink']['muted'] else ''}, source {pv['default_source']}, "
              f"{len(pv['sinks'])} outputs, {len(pv['sources'])} inputs, apps {[(a['title'], a['value']) for a in pv['apps']]})")
    return len(diffs)


def live(seconds, every):
    d = Path(tempfile.mkdtemp(prefix="mars-audio-cmp-"))
    core = start_core(d, os.environ)
    probe = Probe(os.environ, every)
    bad = n = 0
    try:
        end = time.monotonic() + seconds
        while time.monotonic() < end:
            time.sleep(every)
            n += 1
            bad += compare(d, probe, f"sample {n}") > 0
    finally:
        probe.stop()
        core.terminate()
        core.wait(timeout=5)
        shutil.rmtree(d, ignore_errors=True)
    print(f"{n} samples, {bad} with differences")
    return bad


def private():
    run = Path(os.environ["XDG_RUNTIME_DIR"]) / "mars-pwcmp"
    shutil.rmtree(run, ignore_errors=True)
    run.mkdir()
    (run / "pw.conf").write_text(PRIVATE_CONF)
    env = {k: v for k, v in os.environ.items() if k not in ("PIPEWIRE_REMOTE",)}
    env.update(PIPEWIRE_RUNTIME_DIR=str(run), DBUS_SESSION_BUS_ADDRESS="disabled:")
    pw = subprocess.Popen(["pipewire", "-c", str(run / "pw.conf")], env=env, stdout=subprocess.DEVNULL,
                          stderr=open(run / "pw.log", "w"))
    for _ in range(100):
        if (run / "pipewire-0").exists():
            break
        time.sleep(0.05)
    d = Path(tempfile.mkdtemp(prefix="mars-audio-cmp-"))
    core = probe = None
    players = []
    bad = 0

    def sh(*cmd):
        subprocess.run(cmd, env=env, stdout=subprocess.DEVNULL, stderr=subprocess.DEVNULL, timeout=5)

    def node(name):
        out = subprocess.run(["pw-cli", "ls", "Node"], env=env, capture_output=True, text=True, timeout=5).stdout
        cur = None
        for line in out.splitlines():
            line = line.strip()
            if line.startswith("id "):
                cur = line.split()[1].rstrip(",")
            elif line.startswith("node.name") and line.split("=", 1)[1].strip().strip('"') == name:
                return cur
        return None

    def meta(key, value, typed=True):
        if value is None:
            sh("pw-metadata", "-d", "0", key)
        else:
            sh("pw-metadata", "0", key, value, *(["Spa:String:JSON"] if typed else []))

    try:
        core = start_core(d, env)
        probe = Probe(env, 30)
        steps = [
            ("start", lambda: None),
            ("default sink a, source mic", lambda: (meta("default.audio.sink", '{"name":"cmp_sink_a"}'),
                                                     meta("default.audio.source", '{"name":"cmp_mic"}'))),
            ("unequal channels 0.2/0.6", lambda: sh("pw-cli", "set-param", node("cmp_sink_a"), "Props", "{ channelVolumes: [ 0.2, 0.6 ] }")),
            ("unequal channels 0.6/0.2", lambda: sh("pw-cli", "set-param", node("cmp_sink_a"), "Props", "{ channelVolumes: [ 0.6, 0.2 ] }")),
            ("muted", lambda: sh("pw-cli", "set-param", node("cmp_sink_a"), "Props", "{ mute: true }")),
            ("unmuted, 0.0", lambda: sh("pw-cli", "set-param", node("cmp_sink_a"), "Props", "{ mute: false, channelVolumes: [ 0.0, 0.0 ] }")),
            ("tiny 1e-7", lambda: sh("pw-cli", "set-param", node("cmp_sink_a"), "Props", "{ channelVolumes: [ 0.0000001, 0.5 ] }")),
            ("four channels", lambda: sh("pw-cli", "set-param", node("cmp_sink_c"), "Props", "{ channelVolumes: [ 0.9, 0.1, 0.3, 0.3 ] }")),
            ("default -> link-group sink b", lambda: meta("default.audio.sink", '{"name":"cmp_sink_b"}')),
            ("default -> c", lambda: meta("default.audio.sink", '{"name":"cmp_sink_c"}')),
            ("sink key names the mic", lambda: meta("default.audio.sink", '{"name":"cmp_mic"}')),
            ("source key names a virtual", lambda: meta("default.audio.source", '{"name":"cmp_virtual"}')),
            ("source key names the driver", lambda: meta("default.audio.source", '{"name":"Dummy-Driver"}')),
            ("source key not json", lambda: meta("default.audio.source", "cmp_mic")),
            ("source key removed, then set untyped", lambda: (meta("default.audio.source", None),
                                                              meta("default.audio.source", '{"name":"cmp_mic"}', typed=False))),
            ("source key typed again", lambda: meta("default.audio.source", '{"name":"cmp_mic"}')),
            ("sink default removed", lambda: meta("default.audio.sink", None)),
            ("default sink a again", lambda: meta("default.audio.sink", '{"name":"cmp_sink_a"}')),
            ("mic 0.33 muted", lambda: sh("pw-cli", "set-param", node("cmp_mic"), "Props", "{ mute: true, channelVolumes: [ 0.33 ] }")),
        ]
        silence = run / "silence.wav"
        with wave.open(str(silence), "wb") as w:
            w.setnchannels(2), w.setsampwidth(2), w.setframerate(48000)
            w.writeframes(b"\0" * 4 * 48000 * 30)

        def play(media):
            name = f"cmp-play-{len(players)}"
            props = (f'{{ node.name = "{name}" media.name = "{media}" application.name = "Zen" '
                     'application.process.binary = "zen-bin" adapter.auto-port-config = { mode = dsp } }')
            players.append(subprocess.Popen(["pw-cat", "-p", "-P", props, str(silence)],
                                            env=env, stdout=subprocess.DEVNULL, stderr=subprocess.DEVNULL))
            time.sleep(0.5)
            for port in ("FL", "FR"):
                sh("pw-link", f"{name}:output_{port}", f"cmp_sink_a:playback_{port}")

        def stream_default():
            meta("default.audio.sink", '{"name":"cmp-play-0"}')

        def stream_volume():
            sh("pw-cli", "set-param", node("cmp-play-0"), "Props", "{ channelVolumes: [ 0.4, 0.4 ], mute: true }")

        def stop(i):
            players[i].terminate()
            players[i].wait(timeout=5)

        steps += [("a stream plays", lambda: play("Song One")), ("its volume and mute", stream_volume),
                  ("a second app of the same name plays", lambda: play("Song Two")),
                  ("sink key names a stream", stream_default), ("the first stream stops", lambda: stop(0)),
                  ("the second stream stops", lambda: stop(1))]
        for label, fn in steps:
            fn()
            time.sleep(0.6)
            bad += compare(d, probe, label) > 0
        pw.terminate()
        pw.wait(timeout=5)
        time.sleep(0.5)
        s = ctl(d, "snap", "audio")
        print(f"pipewire stopped: core ready={s['ready']} missing={s['missing']}")
        bad += s["ready"] is not False
    finally:
        for p in (probe,):
            if p:
                p.stop()
        for p in players:
            if p.poll() is None:
                p.terminate()
        if core:
            core.terminate()
            core.wait(timeout=5)
        if pw.poll() is None:
            pw.terminate()
            pw.wait(timeout=5)
        shutil.rmtree(d, ignore_errors=True)
        shutil.rmtree(run, ignore_errors=True)
    print(f"{bad} steps with differences")
    return bad


if __name__ == "__main__":
    if "--private" in sys.argv:
        sys.exit(1 if private() else 0)
    args = [a for a in sys.argv[1:] if not a.startswith("--")]
    sys.exit(1 if live(float(args[0]) if args else 60, float(args[1]) if len(args) > 1 else 5) else 0)
