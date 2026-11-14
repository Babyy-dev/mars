"""The background half (mars-power-daemon.service): the power mode follows the charger,
the charge limit is kept, battery saver and warnings, slow-charger and sleep reports,
and the history the panel graphs. See the package docstring.
"""

import os
import select
import subprocess
import time
from datetime import date
from pathlib import Path

from .system import (
    AC_PROFILE, CRITICAL_AT, DEEP_ENOUGH, HEALTH_LOG, HISTORY, KBD_LED, MODES, PROFILE,
    SAMPLE_EVERY, SAVER_AT, SAVER_SCREEN, SLEEP_REPORT_MIN, append_jsonl, battery_info, charger,
    deep_sleep_s, drain_input, fmt_hours, input_nodes, limit_path, load_jsonl, load_state, log, num, on_ac,
    open_inputs, power_event, power_events, profile_choices, read, remember_profile, save_state, set_epp,
    sleep_drained, sleep_rate, trim_history, uevents, write)


TICK_EVERY = 30  # s between battery reads with no power_supply uevent. Plug/unplug and status
# changes come as uevents; whether this firmware also notifies each 1% of capacity is unverified,
# so the saver and critical thresholds still get a fallback read, but a sparing one: each read
# can wake the embedded controller (~110 ms). Anything waiting on a read (a history sample, the
# sleep report, the charger checks) is scheduled sooner by Daemon.schedule().


BOOST_EPP = "performance"
BOOST_HOLD = 1.5  # s at full speed after the last key, click or touch


# ── full speed while the user acts ────────────────────────────────────────────

class Boost:
    """In every mode, the first key, click or touch puts the processor's energy hint (EPP) at
    "performance", and BOOST_HOLD after the last one it goes back to the mode's own. The
    frugal hints cost nothing to keep at rest, but they make whatever starts from rest slow:
    a terminal window took 107 ms to appear at "performance", 117 ms at Balanced's hint,
    272 ms at Quiet's and 307 ms at Low power's (10 launches each, 2026-11-12).

    The input devices are read alongside the compositor (system.open_inputs). They are only
    polled while resting: once boosted they are left alone until the hold runs out, and
    whether anything queued up meanwhile decides if it holds on. So steady typing wakes the
    daemon once per BOOST_HOLD, not once per key, and where the mode's own hint is already
    "performance" (always, on the charger) nothing is polled at all."""

    def __init__(self, poller: select.poll):
        self.poller = poller
        self.fds: dict[int, str] = {}   # fd -> /dev/input/eventN
        self.rest = None                # the mode's own EPP
        self.until = None               # boosted until then (monotonic)
        self.watching = False

    def watch(self, on: bool) -> None:
        if on != self.watching:
            self.watching = on
            for fd in self.fds:
                if on:
                    self.poller.register(fd, select.POLLIN)
                else:
                    self.poller.unregister(fd)

    def rescan(self) -> None:
        """Devices come and go (a mouse, a dock): checked on the daemon's own ticks."""
        if sorted(self.fds.values()) == input_nodes():
            return
        watching = self.watching
        self.watch(False)
        for fd in self.fds:
            os.close(fd)
        self.fds = open_inputs()
        self.watch(watching)

    def take(self, fd: int) -> bool:
        """Read a device's queue off; whether it held anything. A device that's gone is dropped."""
        got = drain_input(fd)
        if got is None:
            if self.watching:
                self.poller.unregister(fd)
            os.close(fd)
            del self.fds[fd]
        return bool(got)

    def set_rest(self, profile: str) -> None:
        """At start and on a mode change: that mode's EPP is where the boost returns to."""
        self.rest = MODES.get(profile, (None,) * 4)[3]
        if not self.rest:
            return
        # mid-boost the hint stays up (the panel wrote the new mode's own when it switched)
        set_epp(self.rest if self.until is None else BOOST_EPP)
        self.watch(self.until is None and self.rest != BOOST_EPP)

    def acted(self, mono: float) -> None:
        for fd in list(self.fds):
            self.take(fd)
        set_epp(BOOST_EPP)
        self.watch(False)
        self.until = mono + BOOST_HOLD

    def expire(self, mono: float) -> None:
        if any([self.take(fd) for fd in list(self.fds)]):  # a list: every queue is read off
            self.until = mono + BOOST_HOLD
            return
        self.until = None
        if self.rest:
            set_epp(self.rest)
            self.watch(self.rest != BOOST_EPP)


# ── daemon ────────────────────────────────────────────────────────────────────

def quiet(cmd: list[str]) -> subprocess.CompletedProcess:
    return subprocess.run(cmd, stdout=subprocess.PIPE, stderr=subprocess.DEVNULL, text=True)


def notify(title: str, body: str, icon: str, urgency: str = "normal", tag: str = "mars-power") -> None:
    quiet(["notify-send", "-a", "Power", "-u", urgency, "-i", icon,
           "-h", f"string:x-canonical-private-synchronous:{tag}", title, body])


def panel_open() -> bool:
    # mars-shell keeps this file while the panel is showing
    return (Path(os.environ.get("XDG_RUNTIME_DIR", "/tmp")) / "mars-shell/power.open").exists()


def osd(profile: str) -> None:
    label, _, icon, _ = MODES[profile]
    quiet(["mars-osd", "show", icon, label])


def drain(f) -> None:
    # sysfs re-arms POLLPRI only after the attribute has been read again
    f.seek(0)
    f.read()


class Daemon:
    def __init__(self):
        self.ac = on_ac()
        self.forced = None          # (profile, osd) we just set ourselves
        mono = time.monotonic()
        self.clock = (mono, time.clock_gettime(time.CLOCK_BOOTTIME))
        self.snapshot = None        # (battery, on AC, deep-sleep counter) before a possible suspend
        self.pending_sleep = None   # (battery, seconds asleep, resumed at, deep-sleep counter)
        self.resumed = False        # the next tick is the first after a suspend or hibernate
        self.last_sample = -SAMPLE_EVERY
        self.health_day = (load_jsonl(HEALTH_LOG)[-1:] or [{}])[0].get("d")
        self.saver_fired = bool(load_state().get("saver"))
        self.critical_fired = False
        self.due = mono              # when the next battery read (tick) is due
        self.plugged(mono)

    def plugged(self, mono: float) -> None:
        self.plugged_at, self.charger_checked = mono, False
        self.drain_since, self.keepup_warned = None, False

    def set_mode(self, profile: str, show_osd: bool) -> None:
        if profile not in profile_choices() or read(PROFILE) == profile:
            return
        try:
            write(PROFILE, profile)
            self.forced = (profile, show_osd)
        except OSError as e:
            log(f"set profile {profile}: {e}")

    def apply_power_source(self, show_osd: bool) -> None:
        """Performance on AC; the remembered battery mode (default balanced) on battery."""
        self.set_mode(AC_PROFILE if self.ac else load_state().get("profile", "balanced"), show_osd)

    def keep_limit(self, after_sleep: bool = False) -> None:
        """The chosen charge limit, written back wherever the firmware doesn't have it: at
        start, and after a sleep (a hibernate powers the embedded controller off)."""
        state, path = load_state(), limit_path()
        if not path or not isinstance(state.get("charge_limit"), int):
            return
        want = 100 if state.get("full_once") else state["charge_limit"]
        if num(path, -1) == want:
            return
        try:
            write(path, want)
        except OSError as e:
            log(f"restore charge limit: {e}")
            if after_sleep:  # mars-galaxybook.service should have re-probed the driver
                notify("Charge limit not restored", f"The firmware isn't answering after the sleep ({e.strerror}) · "
                       "SUPER+SHIFT+R runs setup, which re-probes it", "battery-level-80-symbolic")

    def start(self) -> None:
        state = load_state()
        if state.get("full_once") and not self.ac:  # unplugged while we weren't running
            save_state(full_once=None)
        self.keep_limit()
        self.apply_power_source(show_osd=False)
        self.boost.rescan()
        self.boost.set_rest(read(PROFILE))
        trim_history()

    def on_power_source(self) -> None:
        if self.ac:
            self.plugged(time.monotonic())
            self.saver_fired = self.critical_fired = False
            save_state(saver=None)
        else:
            state, path = load_state(), limit_path()
            if state.get("full_once") and path:
                try:
                    write(path, state.get("charge_limit", 100))
                except OSError as e:
                    log(f"restore charge limit: {e}")
                save_state(full_once=None)
        self.apply_power_source(show_osd=True)
        self.sample(force=True)

    def on_profile_change(self, profile: str) -> None:
        self.boost.set_rest(profile)
        forced, show_osd = self.forced or (None, True)
        self.forced = None
        if profile != forced:
            remember_profile(profile)
        if show_osd and not panel_open():  # the panel shows the change itself
            osd(profile)

    def sample(self, force: bool = False) -> None:
        mono = time.monotonic()
        if not force and mono - self.last_sample < SAMPLE_EVERY:
            return
        info = battery_info()
        if not info:
            return
        self.last_sample = mono
        append_jsonl(HISTORY, {"t": int(time.time()), "c": info["capacity"],
                               "ac": int(self.ac), "chg": int(info["charging"])})
        today = date.today().isoformat()
        if self.health_day != today and info["full"]:
            self.health_day = today
            append_jsonl(HEALTH_LOG, {"d": today, "full": info["full"],
                                      "design": info["design"], "cycles": info["cycles"]})
            trim_history()

    def battery_saver(self, info: dict) -> None:
        self.saver_fired = True
        save_state(saver=True)
        self.set_mode("low-power", show_osd=False)
        quiet(["brightnessctl", "-q", "-d", KBD_LED, "set", "0"])
        screen = quiet(["brightnessctl", "-m", "-c", "backlight"]).stdout.split(",")
        if len(screen) > 3 and int(screen[3].rstrip("%") or 0) > SAVER_SCREEN:
            quiet(["brightnessctl", "-q", "-c", "backlight", "set", f"{SAVER_SCREEN}%"])
        notify("Battery saver on", f"{info['capacity']}% left · Low power mode, screen and keyboard dimmed",
               "battery-level-20-symbolic")

    def report_sleep(self, before: dict, slept: float, after: dict,
                     deep: tuple[float | None, float | None]) -> None:
        """deep: the deep-sleep counter before and after. Its growth over the time asleep is
        how much of the sleep the platform really spent in S0ix; if it went backwards the
        machine powered off in between, i.e. hibernated."""
        if not after["full"] or after["now"] > before["now"]:
            return  # charged while asleep
        lost = 100 * (before["now"] - after["now"]) / after["full"]
        hours = slept / 3600
        last = {"t": int(time.time()), "hours": round(hours, 2), "lost": round(lost, 1)}
        body = f"{before['capacity']}% → {after['capacity']}% over {fmt_hours(hours)}"
        if (rate := sleep_rate(lost, hours)) is not None:
            body += f" · {rate:.1f}%/h"
        title = "Battery drained in sleep" if sleep_drained(lost, hours) else f"Slept {fmt_hours(hours)}"
        if None not in deep:
            if deep[1] < deep[0]:
                last["hibernated"] = True
                body += " · hibernated"
            else:
                share = min(1.0, (deep[1] - deep[0]) / slept)
                last["deep"] = round(share, 3)
                body += f" · {share:.0%} deep sleep"
                if share < DEEP_ENOUGH:
                    title = "Sleep wasn't deep"
        save_state(last_sleep=last)
        notify(title, body, "weather-clear-night-symbolic", tag="mars-power-sleep")

    def woke(self) -> None:
        """On every wake of the loop (any uevent, the timeout): no sysfs read, so it's free.
        CLOCK_MONOTONIC stops in suspend, CLOCK_BOOTTIME doesn't: the difference since the
        last wake is how long we were asleep."""
        mono, boot = time.monotonic(), time.clock_gettime(time.CLOCK_BOOTTIME)
        slept = (boot - self.clock[1]) - (mono - self.clock[0])
        self.clock = (mono, boot)
        if slept > 1:
            self.due = mono  # just resumed: read now, the charger may have changed meanwhile
            self.resumed = True
        if slept > SLEEP_REPORT_MIN and self.snapshot and not self.snapshot[1]:
            self.pending_sleep = (self.snapshot[0], slept, mono, self.snapshot[2])

    def schedule(self, mono: float) -> None:
        """When the next tick is due: TICK_EVERY, or sooner while something waits on a reading:
        the history sample (SAMPLE_EVERY), the sleep report (10 s after resume, so the battery
        driver has refreshed), the slow-charger check (5 s after a plug), the keep-up warning
        (60 s of draining on AC). A moment already past doesn't count (the tick couldn't act
        on it: no battery info), or we'd spin."""
        soon = [mono + TICK_EVERY, self.last_sample + SAMPLE_EVERY]
        if self.pending_sleep:
            soon.append(self.pending_sleep[2] + 10)
        if self.ac and not self.charger_checked:
            soon.append(self.plugged_at + 5)
        if self.ac and self.drain_since and not self.keepup_warned:
            soon.append(self.drain_since + 60)
        self.due = min(t for t in soon if t > mono) + 0.1  # past the `>` the checks use

    def tick(self) -> None:
        """Read the battery and act on it. Each read is a trip to the embedded controller."""
        mono = time.monotonic()
        self.boost.rescan()
        try:
            self.check(mono)
        finally:
            self.schedule(time.monotonic())

    def check(self, mono: float) -> None:
        if on_ac() != self.ac:
            self.ac = not self.ac
            self.on_power_source()
        info = battery_info()
        if not info:
            return
        if self.resumed:
            self.resumed = False
            self.keep_limit(after_sleep=True)
        if self.pending_sleep:
            # give the battery driver a few seconds to refresh after resume
            if mono - self.pending_sleep[2] >= 10:
                before, slept, _, deep_before = self.pending_sleep
                self.pending_sleep = None
                if not self.ac:
                    self.report_sleep(before, slept, info, (deep_before, deep_sleep_s()))
        else:
            self.snapshot = (info, self.ac, deep_sleep_s())

        cap = info["capacity"]
        if not self.ac and info["status"] == "Discharging":
            if cap <= CRITICAL_AT and not self.critical_fired:
                self.critical_fired = True
                notify("Battery critical", f"{cap}% left · plug in now", "battery-level-10-symbolic",
                       urgency="critical")
            if cap <= SAVER_AT and not self.saver_fired:
                self.battery_saver(info)
        if cap > SAVER_AT + 5:
            self.saver_fired = self.critical_fired = False

        if self.ac:
            if not self.charger_checked and mono - self.plugged_at > 5:
                self.charger_checked = True
                c = charger()
                if c and not c["pd"]:
                    notify("Slow charger", f"{c['label']} · not enough to run the laptop, it may still drain",
                           "ac-adapter-symbolic")
            # Really discharging on AC (not the firmware's drain to the limit)
            if info["status"] == "Discharging" and cap <= info["limit"]:
                self.drain_since = self.drain_since or mono
                if mono - self.drain_since > 60 and not self.keepup_warned:
                    self.keepup_warned = True
                    notify("Charger can't keep up",
                           f"Draining at {info['watts']:.0f} W while plugged in · try a stronger charger",
                           "ac-adapter-symbolic")
            else:
                self.drain_since = None
        self.sample()

    def run(self) -> int:
        poller = select.poll()
        boost = self.boost = Boost(poller)
        self.start()
        last = read(PROFILE)
        prof = open(PROFILE)
        drain(prof)
        udev = uevents()
        poller.register(prof, select.POLLPRI | select.POLLERR)
        poller.register(udev, select.POLLIN)
        while True:
            # Wakes: the profile attribute (Fn+F11 is handled inside the driver, which
            # notifies it), any kernel uevent, the next tick falling due, and for the boost
            # the first input while resting or its hold running out. Only a power_supply
            # uevent or the deadline reads the battery; the rest of the kernel's chatter
            # (USB, input, backlight...) is read off and dropped.
            power = profile_notified = acted = False
            wake = min(self.due, boost.until) if boost.until else self.due
            for fd, _ in poller.poll(max(0.0, wake - time.monotonic()) * 1000):
                if fd == prof.fileno():
                    drain(prof)
                    profile_notified = True
                elif fd == udev.fileno():
                    power = power_events(udev)
                else:
                    acted = True
            mono = time.monotonic()
            if acted:
                boost.acted(mono)
            elif boost.until and mono >= boost.until:
                boost.expire(mono)
            if power:
                time.sleep(0.2)  # a plug brings a burst of uevents: one read after it
                power_events(udev)
            self.woke()
            if power or time.monotonic() >= self.due:
                self.tick()
            elif not profile_notified:
                continue
            profile = read(PROFILE)
            if profile != last and profile in MODES:
                last = profile
                self.on_profile_change(profile)
