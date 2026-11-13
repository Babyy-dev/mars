"""Adding and removing servers: configs go to /etc/wireguard through /etc/mars/vpn-helper,
with one password prompt however many there are."""

import os
import re
import shutil
import zipfile
from pathlib import Path

from .places import fetch_places
from .state import HELPER, MULLVAD_NAME, NO_HELPER, RUN_DIR, load_state, quiet
from .tunnel import disconnect


def profile_name(stem: str, taken: set[str]) -> str:
    s = re.sub(r"^(protonvpn|proton|pvpn|mullvad)[-_ #]*", "", stem.lower())
    s = re.sub(r"[^a-z0-9_=+.-]+", "-", s)
    s = re.sub(r"-{2,}", "-", s).strip("-.")[:15].strip("-.") or "vpn"
    name, i = s, 2
    while name in taken:
        name = f"{s[:12].rstrip('-.')}-{i}"
        i += 1
    return name


def unpack(paths: list[str], into: Path) -> tuple[list[Path], list[str]]:
    """.conf files as they are; .zip files (Mullvad's "all countries" download) opened up.
    -> (config files, names of things that weren't configs)"""
    confs, skipped = [], []
    for path in map(Path, paths):
        if zipfile.is_zipfile(path):
            with zipfile.ZipFile(path) as z:
                for info in z.infolist():
                    base = os.path.basename(info.filename)
                    if not base.endswith(".conf") or info.is_dir() or info.file_size > 64 * 1024:
                        continue
                    dest = into / f"{len(confs):04d}" / base  # same names in two folders stay apart
                    dest.parent.mkdir(parents=True, exist_ok=True)
                    dest.write_bytes(z.read(info))
                    confs.append(dest)
        elif path.suffix == ".conf" and path.is_file():
            confs.append(path)
        else:
            skipped.append(path.name)
    return confs, skipped


def import_files(paths: list[str]) -> tuple[list[str], str | None]:
    """-> (names imported, error). One password prompt however many files."""
    if not os.path.exists(HELPER):
        return [], NO_HELPER
    work = RUN_DIR / f"import-{os.getpid()}"  # tmpfs, ours only: the keys never touch the disk
    shutil.rmtree(work, ignore_errors=True)
    work.mkdir(parents=True, mode=0o700)
    try:
        confs, skipped = unpack(paths, work)
        args, names, taken = [], [], set()
        for conf in confs:
            try:
                text = conf.read_text()
            except (OSError, UnicodeDecodeError):
                skipped.append(conf.name)
                continue
            if "[Interface]" not in text or "[Peer]" not in text:
                skipped.append(conf.name)
                continue
            name = profile_name(conf.stem, taken)  # an existing server of that name is replaced
            taken.add(name)
            names.append(name)
            args += [name, str(conf.resolve())]
        if not args:
            return [], f"No WireGuard configs in {', '.join(skipped)}" if skipped else "Nothing to add"
        r = quiet(["pkexec", HELPER, "import", *args])
    finally:
        shutil.rmtree(work, ignore_errors=True)
    if r.returncode in (126, 127):
        return [], "Cancelled"
    if r.returncode:
        return [], r.stderr.strip().removeprefix("vpn-helper: ") or "Adding failed"
    if any(MULLVAD_NAME.fullmatch(n) for n in names):
        fetch_places()
    return names, f"Skipped {len(skipped)} that weren't WireGuard configs" if skipped else None


def remove_profiles(names: list[str]) -> str | None:
    if not os.path.exists(HELPER):
        return NO_HELPER
    if load_state().get("profile") in names:
        disconnect()
    r = quiet(["pkexec", HELPER, "remove", *names])
    if r.returncode in (126, 127):
        return "Cancelled"
    return (r.stderr.strip().removeprefix("vpn-helper: ") or "Removing failed") if r.returncode else None
