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
