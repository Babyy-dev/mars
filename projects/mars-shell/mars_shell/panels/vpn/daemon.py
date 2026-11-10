"""The background half (mars-vpn-daemon.service): connect on untrusted Wi-Fi, notice a
tunnel that drops or goes silent and bring it back, and keep the bar's file current."""

import os
import select
import signal
import subprocess
import threading
import time

from .network import current_wifi, remember_exit
from .places import describe, key_title, profile, target
from .state import PIDFILE, RUN_DIR, as_daemon, load_state, log, notify, save_state
from .tunnel import (bypassed, connect, connect_to, disconnect, killswitch_owner, lower_killswitches,
                     raise_killswitch, systemctl, traffic, tunnel, wg_error, wg_unit)
from .waybar import bar_json, write_bar

GRACE = 25           # s after a change before a missing tunnel counts as dropped
TICK_ON = 10         # s between looks at a connected tunnel's counters
TICK_VERIFY = 3      # ...while waiting for the first data back
RETRY_MIN, RETRY_MAX = 10, 300
STALL_AFTER = 75     # s of sending with nothing coming back = not responding
SILENT_RESTART = 45  # s a tunnel may stay silent from the start before it's restarted
RECHECK_ROUTES = 3   # s between seeing traffic go around the tunnel and believing it


class Daemon:
    """One select() loop. Wakes on: link and routing rule changes (ip monitor), iwd signals (gdbus monitor),
    SIGUSR1 from the menu/CLI after they change something, finished exit lookups, and its
    own timers. With nothing connected and nothing happening it sleeps indefinitely."""

    def __init__(self):
        as_daemon()
        RUN_DIR.mkdir(parents=True, exist_ok=True)
        PIDFILE.write_text(str(os.getpid()))
        self.wake_r, self.wake_w = os.pipe()
        os.set_blocking(self.wake_r, False)
        os.set_blocking(self.wake_w, False)
        signal.set_wakeup_fd(self.wake_w)
        signal.signal(signal.SIGUSR1, lambda *_: None)
        self.links = subprocess.Popen(["ip", "-o", "monitor", "link", "rule"], stdout=subprocess.PIPE,
                                      stderr=subprocess.DEVNULL)
        self.iwd = subprocess.Popen(["gdbus", "monitor", "--system", "--dest", "net.connman.iwd"],
                                    stdout=subprocess.PIPE, stderr=subprocess.DEVNULL)
        self.due = {}                  # job -> monotonic time
        self.ssid = current_wifi()
        self.up = tunnel()
        self.dropped_at = None         # when the tunnel went missing (None: it hasn't)
        self.retry_at, self.backoff = 0.0, RETRY_MIN
        self.counters = None           # (name, since, rx packets, tx packets) for stall checks
        self.silent_told = False
        self.routes = "check"          # check: links or rules changed; suspect: saw a bypass once
        self.bar = None

    def later(self, job: str, delay: float):
        at = time.monotonic() + delay
        self.due[job] = min(self.due.get(job, at), at)

    def wake(self):
        try:
            os.write(self.wake_w, b"!")
        except BlockingIOError:
            pass

    def run(self) -> int:
        self.start()
        poller = select.poll()
        for f in (self.links.stdout, self.iwd.stdout):
            poller.register(f, select.POLLIN)
        poller.register(self.wake_r, select.POLLIN)
        while True:
            timeout = None
            if self.due:
                timeout = max(0, min(self.due.values()) - time.monotonic()) * 1000
            for fd, _ in poller.poll(timeout):
                if fd == self.wake_r:
                    while True:
                        try:
                            if not os.read(fd, 512):
                                break
                        except BlockingIOError:
                            break
                    self.later("check", 0)
                    continue
                if not os.read(fd, 65536):
                    if fd == self.links.stdout.fileno():
                        return 1  # ip monitor died; let systemd restart us
                    poller.unregister(fd)  # gdbus gone: no auto-connect until restart
                    continue
                # wg-quick adds addresses and routes in a burst; iwd sends a burst per roam
                if fd == self.links.stdout.fileno():
                    self.routes = self.routes or "check"
                    self.later("check", 0.4)
                else:
                    self.later("network", 0.8)
            now = time.monotonic()
            for job in [j for j, t in self.due.items() if t <= now]:
                del self.due[job]
                try:
                    getattr(self, job)()
                except Exception as e:  # keep the loop alive; the journal gets the why
                    log(f"mars-vpn: {job}: {e!r}")

    def start(self):
        state = load_state()
        intended = state.get("profile")
        if intended and not self.up:
            # meant to be on (from before a reboot or logout): bring it back
            if err := connect(intended, auto=bool(state.get("auto_on"))):
                log(f"mars-vpn: reconnecting {intended}: {err}")
            self.up = tunnel()
        elif not intended:
            self.on_network(self.ssid)
        self.fetch_exit()
        self.check()

    def network(self):
        ssid = current_wifi()
        # None is a moment between networks, or iwd busy with another interface (a hotspot's
        # ap0 coming and going): not a network to act on. Coming back to the same one after it
        # is no change, so a flap can't count as arriving on a trusted network.
        if ssid is not None and ssid != self.ssid:
            self.ssid = ssid
            self.on_network(ssid)
            self.fetch_exit()
            self.check()

    def on_network(self, ssid: str | None):
        state = load_state()
        if not ssid or not state.get("auto", True):
            return
        trusted = ssid in state.get("trusted", [])
        intended = state.get("profile")
        if not trusted and not intended:
            key = target()
            if not key:
                return
            log(f"mars-vpn: {ssid} isn't trusted; connecting to {key}")
            err = connect_to(key, auto=True)
            self.up = tunnel()
            if err:
                notify("VPN didn't turn on", f"{ssid} isn't trusted, but: {err}",
                       "network-vpn-disconnected-symbolic", "critical")
            else:
                notify("VPN on", f"{ssid} isn't a trusted network · {key_title(key)}")
        elif trusted and intended and state.get("auto_on"):
            log(f"mars-vpn: {ssid} is trusted and {intended} was turned on for an untrusted network; "
                "disconnecting")
            disconnect()
            self.up = None
            notify("VPN off", f"{ssid} is trusted", "network-vpn-disconnected-symbolic")

    def fetch_exit(self):
        name = tunnel()

        def work():
            remember_exit(name)
            self.wake()
        threading.Thread(target=work, daemon=True).start()

    def render(self):
        out = bar_json()
        if out != self.bar:
            write_bar(out)
            self.bar = out

    def check(self):
        now, state = time.time(), load_state()
        intended, name = state.get("profile"), tunnel()
        settling = now - state.get("changed", 0) < GRACE

        if intended and not profile(intended):  # removed while connected
            save_state(profile=None, auto_on=None, changed=now)
            intended = None
        if name and name != intended and not settling:  # brought up outside mars-vpn
            save_state(profile=name, last=name, up_since=now, changed=now)
            intended = name

        if name != self.up:
            self.up, self.counters, self.silent_told = name, None, False
            if name and self.dropped_at:
                notify("VPN back", describe(name))
            if name:
                self.dropped_at, self.backoff, self.retry_at = None, RETRY_MIN, 0.0
            self.fetch_exit()  # also the first traffic through a new tunnel: it proves it works

        if intended and not name:
            if settling:
                self.later("check", GRACE - (now - state.get("changed", 0)) + 0.5)
            else:
                self.on_dropped(intended, state, now)
                self.later("check", max(1.0, self.retry_at - now))
        elif intended and name:
            if self.routes:
                self.check_routes(name, state, now)
            verified = self.check_stall(name, state, now)
            self.later("check", TICK_ON if verified else TICK_VERIFY)
        else:
            self.dropped_at = None
            if not settling and killswitch_owner():
                lower_killswitches()
        self.render()

    def on_dropped(self, intended: str, state: dict, now: float):
        ks = state.get("killswitch", False)
        if self.dropped_at is None:
            self.dropped_at = now
            if ks:
                notify("VPN disconnected", f"Internet is blocked until {describe(intended)} is back. "
                       "Reconnecting…", "network-vpn-disconnected-symbolic", "critical")
            else:
                notify("VPN disconnected", f"You're not protected until {describe(intended)} is back. "
                       "Reconnecting…", "network-vpn-disconnected-symbolic", "critical")
        if ks and killswitch_owner() != intended:
            raise_killswitch(intended)
        if now >= self.retry_at:
            err = systemctl("restart", wg_unit(intended))
            if err:
                log(f"mars-vpn: reconnecting {intended}: {wg_error(intended, err)}")
            else:
                save_state(up_since=now)
                if ks:
                    raise_killswitch(intended)
            self.retry_at = now + self.backoff
            self.backoff = min(self.backoff * 2, RETRY_MAX)

    def check_routes(self, name: str, state: dict, now: float):
        """Traffic should go through the tunnel. If it goes around it (twice, a few seconds
        apart: wg-quick's own start passes through that state), say so and restart it."""
        if not bypassed(name):
            self.routes = None
            if state.get("bypassed"):
                save_state(bypassed=None)
                self.backoff, self.retry_at = RETRY_MIN, 0.0
                notify("VPN back", describe(name))
                self.fetch_exit()
            return
        if self.routes != "suspect" and state.get("bypassed") != name:
            self.routes = "suspect"
            self.later("check", RECHECK_ROUTES)
            return
        self.routes = "suspect"
        self.later("check", RECHECK_ROUTES)
        if state.get("bypassed") != name:
            log(f"mars-vpn: traffic is going around {name}; restarting it")
            save_state(bypassed=name)
            notify("VPN not protecting you", f"Traffic was going around {describe(name)}. Reconnecting…",
                   "network-vpn-disconnected-symbolic", "critical")
        if now < self.retry_at:
            return
        if err := systemctl("restart", wg_unit(name)):
            log(f"mars-vpn: restarting {name}: {wg_error(name, err)}")
        else:
            save_state(up_since=now)
            if killswitch_owner() == name:
                raise_killswitch(name)
        self.retry_at = now + self.backoff
        self.backoff = min(self.backoff * 2, RETRY_MAX)

    def check_stall(self, name: str, state: dict, now: float) -> bool:
        """-> whether the tunnel has shown it works (data came back)."""
        _, _, rx, tx = traffic(name)
        if rx == 0:
            # never answered: wrong key, server gone, or a network that blocks WireGuard
            if now - state.get("up_since", now) > SILENT_RESTART and now >= self.retry_at:
                if not self.silent_told:
                    notify("VPN not responding", f"{describe(name)} isn't answering. Trying again…",
                           "network-vpn-acquiring-symbolic")
                    self.silent_told = True
                if not systemctl("restart", wg_unit(name)):
                    save_state(up_since=now, changed=now)
                    if killswitch_owner() == name:
                        raise_killswitch(name)
                    self.fetch_exit()
                self.retry_at = now + self.backoff
                self.backoff = min(self.backoff * 2, RETRY_MAX)
            return False
        if self.silent_told:
            self.silent_told = False
            notify("VPN connected", describe(name))
        if not self.counters or self.counters[0] != name or rx > self.counters[2]:
            self.counters = (name, now, rx, tx)
            return True
        if now - self.counters[1] > STALL_AFTER and tx - self.counters[3] >= 10:
            # sending for a while and nothing came back: the server or the path is gone
            log(f"mars-vpn: {name} stopped answering; restarting it")
            notify("VPN not responding", f"Reconnecting to {describe(name)}…", "network-vpn-acquiring-symbolic")
            self.counters = None
            if not systemctl("restart", wg_unit(name)) and killswitch_owner() == name:
                raise_killswitch(name)
            save_state(changed=now, up_since=now)
        return True
