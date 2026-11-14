"""Claude Code sessions on the machines VS Code works on over Remote-SSH. No GTK.

A VS Code window connected over Remote-SSH ("crossfield [SSH: devbox] · README.md") runs
its extensions on that machine, Claude Code's too, so a chat there writes its session file
there (~/.claude/sessions on that machine), and nothing here sees it. So for each machine
a VS Code window is on, one ssh connection runs a small bash loop there that sends what
Sessions reads here: each session file, the start time of its process (/proc stat field
22, empty once it's gone), and the few lines at its transcript's end that its title and
last step come from. The loop looks once a second, sends only what changed, and ends when
the connection does (its stdin closes). Only bash, awk and coreutils, which VS Code's own
server needs there too.

ssh signs in as VS Code's connection does (a key, the session's ssh-agent) and never
asks (BatchMode): a machine it can't reach without asking shows no sessions, and is tried
again later. A connection starts when a window on its machine opens and stops when the
last one closes."""

import itertools
import re
import shlex
import sys

from gi.repository import Gio, GLib

from mars_shell.shared import hypr
from mars_shell.shared.apps import VSCODE_CLASSES, vscode_remote

TAIL = 256 * 1024
SETTLE_MS = 500                     # window events in a burst: one look at the windows
RETRY_S = (10, 30, 60, 120, 300)    # a connection that failed is tried again after these
VERSIONS = itertools.count(1)       # each transcript end received, numbered (for caches)

# Sent to the other machine: no "!" (csh's history), and only ' quoted by shlex.
SCRIPT = r"""
d="${CLAUDE_CONFIG_DIR:-$HOME/.claude}"
declare -A path stamp sent
prev=-  # (the first list goes out even if empty: it says the link works)
while :; do
  out=
  for f in "$d"/sessions/*.json; do
    [[ -f $f ]] || continue
    body=$(< "$f") || continue
    body=${body//$'\n'/ }
    pid=${f##*/}; pid=${pid%.json}
    start=-
    if [[ -r /proc/$pid/stat ]]; then
      s=$(< "/proc/$pid/stat"); s=${s##*) }
      read -ra a <<< "$s"; start=${a[19]:--}
    fi
    out+="S $pid $start $body"$'\n'
    [[ $body =~ \"sessionId\":\"([^\"]+)\" ]] || continue
    id=${BASH_REMATCH[1]}
    t=${path[$id]}
    [[ -f $t ]] || { t=$(ls "$d"/projects/*/"$id".jsonl 2> /dev/null | head -n 1); path[$id]=$t; }
    [[ -n $t ]] || continue
    st=$(stat -c '%s %Y' "$t" 2> /dev/null) || continue
    [[ ${stamp[$id]} == "$st" ]] && continue
    stamp[$id]=$st
    lines=$(tail -c TAIL "$t" | awk -v cut=$(( ${st% *} > TAIL )) '
      NR == 1 && cut { next }
      index($0, "\"type\":\"custom-title\"") { c = $0 }
      index($0, "\"type\":\"ai-title\"") { a = $0 }
      index($0, "\"type\":\"last-prompt\"") { p = $0 }
      index($0, "\"isSidechain\":true") == 0 &&
        ((index($0, "\"type\":\"assistant\"") && index($0, "\"tool_use\"")) ||
         (index($0, "\"type\":\"user\"") && index($0, "\"tool_result\"") == 0)) { s = $0 }
      END { if (c != "") print c; if (a != "") print a; if (p != "") print p; if (s != "") print s }')
    [[ ${sent[$id]} == "$lines" ]] && continue
    sent[$id]=$lines
    printf 'T %s\n' "$id"; [[ -z $lines ]] || printf '%s\n' "$lines"; printf '.\n'
  done
  [[ $out == "$prev" ]] || { printf 'L\n%s.\n' "$out"; prev=$out; }
  if read -t 1 _; then :; elif (( $? <= 128 )); then exit 0; fi
done
""".replace("TAIL", str(TAIL))


def log(msg: str) -> None:
    print(f"mars-shell: claude: {msg}", file=sys.stderr, flush=True)


def command(host: str) -> list[str]:
    return ["ssh", "-T", "-o", "BatchMode=yes", "-o", "ConnectTimeout=15",
            "-o", "ServerAliveInterval=30", "-o", "ServerAliveCountMax=3",
            host, "bash -c " + shlex.quote(SCRIPT)]


def hex_address(address: str) -> str:
    """An event's window address as the clients list has it ("0x55d4...")."""
    address = address.strip()
    return address if address.startswith("0x") else f"0x{address}"


class Link:
    """One machine's connection: its sessions (pid, start time, file) and transcript ends."""

    def __init__(self, host: str, changed, stepped):
        self.host = host
        self.changed = changed            # the list of sessions changed
        self.stepped = stepped            # a transcript's end changed
        self.sessions: list[tuple[int, str, str]] = []
        self.tails: dict[str, tuple[int, bytes]] = {}  # session id -> (version, its lines)
        self.proc = None
        self.cancel = None
        self.retry = 0
        self.failures = 0
        self.got_any = False
        self.block: list[bytes] | None = None
        self.kind = None                  # b"L", or a transcript's session id
        self.start()

    def start(self) -> bool:
        self.retry = 0
        self.got_any = False
        self.block = None
        try:
            self.proc = Gio.Subprocess.new(
                command(self.host),
                Gio.SubprocessFlags.STDIN_PIPE | Gio.SubprocessFlags.STDOUT_PIPE
                | Gio.SubprocessFlags.STDERR_PIPE)
        except GLib.Error as e:
            log(f"{self.host}: {e.message}")
            self.ended()
            return GLib.SOURCE_REMOVE
        self.cancel = Gio.Cancellable()
        self.stream = Gio.DataInputStream.new(self.proc.get_stdout_pipe())
        self.stream.read_line_async(GLib.PRIORITY_DEFAULT, self.cancel, self.got_line, None)
        self.proc.wait_async(self.cancel, self.exited, None)
        return GLib.SOURCE_REMOVE

    def got_line(self, stream, result, _data) -> None:
        try:
            line, _n = stream.read_line_finish(result)
        except GLib.Error:
            return
        if not line:
            return  # closed (the stream has no empty lines): exited() follows
        self.got_any = True
        self.take(bytes(line))
        stream.read_line_async(GLib.PRIORITY_DEFAULT, self.cancel, self.got_line, None)

    def take(self, line: bytes) -> None:
        if self.block is None:
            if line == b"L":
                self.kind, self.block = b"L", []
            elif line.startswith(b"T "):
                self.kind, self.block = line[2:].decode(errors="replace"), []
            return
        if line != b".":
            self.block.append(line)
            return
        block, self.block = self.block, None
        if self.kind == b"L":
            found = []
            for row in block:
                parts = row.split(b" ", 3)
                if len(parts) == 4 and parts[0] == b"S" and parts[1].isdigit():
                    start = parts[2].decode()
                    found.append((int(parts[1]), "" if start == "-" else start, parts[3].decode(errors="replace")))
            self.sessions = found
            live = {sid for _p, _s, body in found for sid in re.findall(r'"sessionId":"([^"]+)"', body)}
            self.tails = {k: v for k, v in self.tails.items() if k in live}
            self.changed()
        else:
            self.tails[self.kind] = (next(VERSIONS), b"\n".join(block))
            self.stepped()

    def exited(self, proc, result, _data) -> None:
        try:
            proc.wait_finish(result)
        except GLib.Error:
            return  # stopped
        err = proc.get_stderr_pipe().read_bytes(4096, None).get_data().decode(errors="replace").strip()
        if err and not self.got_any:
            log(f"{self.host}: {err.splitlines()[-1]}")
        self.ended()

    def ended(self) -> None:
        self.proc = None
        if self.sessions:
            self.sessions = []
            self.changed()
        self.failures = 0 if self.got_any else self.failures + 1
        wait = RETRY_S[min(self.failures, len(RETRY_S) - 1)] if self.failures else RETRY_S[0]
        self.retry = GLib.timeout_add_seconds(wait, self.start)

    def stop(self) -> None:
        if self.retry:
            GLib.source_remove(self.retry)
            self.retry = 0
        if self.cancel:
            self.cancel.cancel()
        if self.proc:
            self.proc.force_exit()
            self.proc = None
        had = bool(self.sessions)
        self.sessions, self.tails = [], {}
        if had:
            self.changed()


class Remotes:
    """The machines VS Code windows work on over Remote-SSH, each with its Link."""

    def __init__(self, changed, stepped):
        self.changed = changed
        self.stepped = stepped
        self.links: dict[str, Link] = {}
        self.remote_windows: set[str] = set()  # addresses of VS Code windows on another machine
        self.pending = 0
        self.events = hypr.Events(self.on_event)

    def on_event(self, name: str, data: str) -> None:
        if name == "connected":
            look = True
        elif name == "openwindow":
            parts = data.split(",", 3)
            look = len(parts) > 2 and parts[2].lower() in VSCODE_CLASSES
        elif name == "windowtitlev2":
            address, _, title = data.partition(",")
            look = "[SSH: " in title or hex_address(address) in self.remote_windows
        elif name == "closewindow":
            look = hex_address(data) in self.remote_windows
        else:
            look = False
        if look and not self.pending:
            self.pending = GLib.timeout_add(SETTLE_MS, self.look)

    def look(self) -> bool:
        self.pending = 0
        hosts, windows = set(), set()
        for w in hypr.query("clients") or []:
            if (w.get("class") or "").lower() not in VSCODE_CLASSES:
                continue
            host = vscode_remote(w.get("title") or "")
            if host:
                hosts.add(host)
                windows.add(w.get("address"))
        self.remote_windows = windows
        for host in [h for h in self.links if h not in hosts]:
            self.links.pop(host).stop()
        for host in hosts - self.links.keys():
            self.links[host] = Link(host, self.changed, self.stepped)
        return GLib.SOURCE_REMOVE

    def sessions(self):
        """(host, pid, start time or "", session file) of every session on another machine."""
        for host, link in self.links.items():
            for pid, start, body in link.sessions:
                yield host, pid, start, body

    def tail(self, host: str, sid: str) -> tuple[int, bytes] | None:
        link = self.links.get(host)
        return link.tails.get(sid) if link else None
