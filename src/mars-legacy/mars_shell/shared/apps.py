"""Which installed app a window is, from its class (Hyprland's): the launcher's open
windows, the Dictation window's history. Gio only, no GTK."""

from gi.repository import Gio


def installed() -> list[Gio.DesktopAppInfo]:
    """The apps a menu shows (not NoDisplay helpers, like an editor's URL handler)."""
    return [a for a in Gio.AppInfo.get_all() if isinstance(a, Gio.DesktopAppInfo) and a.should_show()]


def by_class(apps: list[Gio.DesktopAppInfo]) -> dict[str, Gio.DesktopAppInfo]:
    """window class (lowercase) -> its app: by StartupWMClass, else by the entry's name
    ("firefox.desktop"), or its last part ("org.gnome.Nautilus" -> "nautilus")."""
    out = {}
    for app in apps:
        stem = (app.get_id() or "").removesuffix(".desktop").lower()
        out.setdefault(stem, app)
        out.setdefault(stem.rsplit(".", 1)[-1], app)
        if wm := app.get_startup_wm_class():
            out[wm.lower()] = app
    return out


# VS Code's entry, by every name it has shipped under (1.146 renamed code.desktop)
VSCODE = ("com.microsoft.VSCode.desktop", "code.desktop", "code-oss.desktop", "visual-studio-code.desktop")
# ... and its windows' class (lowercase): 1.146 took the new entry's name for it too
VSCODE_CLASSES = {"com.microsoft.vscode", "code", "code-oss", "vscodium"}
# window.title is "${rootName}${separator}${activeEditorShort}" (vscode/.../settings.json),
# with this separator: "stow · panel.py", and a Claude chat's tab is the chat's title
VSCODE_SEPARATOR = " · "


def vscode_windows(windows: list[dict]) -> list[dict]:
    """The VS Code windows among Hyprland's clients."""
    return [w for w in windows if (w.get("class") or "").lower() in VSCODE_CLASSES]


def vscode_title(title: str) -> tuple[str, str]:
    """(folder, active tab) from a VS Code window's title: "stow · panel.py" -> ("stow",
    "panel.py"), "stow" -> ("stow", ""). VS Code's default title ("panel.py - stow -
    Visual Studio Code") reads too."""
    root, tab = _vscode_parts(title)
    return root.split(" [", 1)[0], tab  # (" [SSH: devbox]", " [Extension Development Host]")


def vscode_remote(title: str) -> str:
    """The machine a VS Code window works on over Remote-SSH, from its title ("crossfield
    [SSH: devbox] · README.md" -> "devbox"); "" for one on this machine."""
    root, _tab = _vscode_parts(title)
    _, mark, rest = root.partition(" [SSH: ")
    return rest.split("]", 1)[0].strip() if mark else ""


def _vscode_parts(title: str) -> tuple[str, str]:
    title = title.strip()
    if title.endswith(" - Visual Studio Code"):
        parts = title.split(" - ")[:-1]
        return parts[-1], " - ".join(parts[:-1])
    root, _, tab = title.partition(VSCODE_SEPARATOR)
    return root, tab


def find(*ids: str) -> Gio.DesktopAppInfo | None:
    """The first of these .desktop ids that's installed, else None. Gio's constructor raises
    (TypeError) for a missing one rather than returning None, so never call it bare."""
    for desktop_id in ids:
        try:
            if app := Gio.DesktopAppInfo.new(desktop_id):
                return app
        except TypeError:
            pass
    return None
