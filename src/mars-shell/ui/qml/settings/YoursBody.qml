pragma ComponentBehavior: Bound
import QtQuick
import QtCore

Column {
    id: yours

    required property var wallpaper
    required property list<string> colours
    required property real strength
    required property string schemeName
    required property string editing
    signal opened(string path)
    signal cancelled()
    signal used(string path, real strength)

    property bool choosing: false
    readonly property string origin: wallpaper.origin ?? ""
    readonly property bool mineInUse: origin.startsWith("file:")
    readonly property url file: StandardPaths.writableLocation(StandardPaths.ConfigLocation) + "/mars/theme/wallpaper"

    function choose(): void {
        choosing = true
        Core.call("wallpaper.choose", {}, (ok, reply) => {
            yours.choosing = false
            if (ok && reply.path)
                yours.opened(reply.path)
        })
    }

    topPadding: Tokens.settingsCardPad
    bottomPadding: Tokens.settingsCardPad
    spacing: Tokens.settingsCardPad

    WallpaperTile {
        x: Tokens.settingsCardPad
        visible: yours.editing === "" && yours.mineInUse
        width: Tokens.wallpaperThumbMin
        height: Math.round(width / Tokens.wallpaperAspect)
        source: `${yours.file}?${encodeURIComponent(yours.origin)}&${yours.wallpaper.bytes ?? 0}`
        name: yours.wallpaper.name ?? ""
        chosen: true
    }
    DropZone {
        x: Tokens.settingsCardPad
        width: yours.width - 2 * Tokens.settingsCardPad
        visible: yours.editing === ""
        glyph: Tokens.glyphImage
        text: "Choose a picture"
        busy: yours.choosing
        onClicked: if (!yours.choosing) yours.choose()
        onDropped: path => yours.opened(path)
    }
    WallpaperEditor {
        x: Tokens.settingsCardPad
        width: yours.width - 2 * Tokens.settingsCardPad
        visible: yours.editing !== ""
        path: yours.editing
        colours: yours.colours
        startStrength: yours.strength
        schemeName: yours.schemeName
        onCancelled: yours.cancelled()
        onUsed: strength => yours.used(yours.editing, strength)
    }
}
