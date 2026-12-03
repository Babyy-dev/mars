pragma ComponentBehavior: Bound
import QtQuick

Column {
    id: yours

    required property var wallpaper
    required property list<string> colours
    required property real defaultStrength
    required property string schemeName
    required property string editing
    required property var run
    signal opened(string path)
    signal cancelled()
    signal used(string path, real strength)

    readonly property string origin: wallpaper.origin ?? ""
    readonly property bool mineInUse: origin.startsWith("file:")

    function choose(): void {
        fileChoice.run("", done => yours.run("wallpaper.choose", {}, (ok, reply) => {
            done(ok, reply)
            if (ok && reply.path)
                yours.opened(reply.path)
        }))
    }

    topPadding: Tokens.settingsCardPad
    bottomPadding: Tokens.settingsCardPad
    spacing: Tokens.settingsCardPad

    InFlight { id: fileChoice }

    WallpaperTile {
        x: Tokens.settingsCardPad
        visible: yours.editing === "" && yours.mineInUse
        width: Tokens.wallpaperThumbMin
        height: Math.round(width / Tokens.wallpaperAspect)
        source: Tokens.wallpaperUrl(yours.wallpaper)
        name: yours.wallpaper.name ?? ""
        chosen: true
    }
    DropZone {
        x: Tokens.settingsCardPad
        width: yours.width - 2 * Tokens.settingsCardPad
        visible: yours.editing === ""
        glyph: Tokens.glyphImage
        text: "Choose a picture"
        busy: fileChoice.running
        onClicked: yours.choose()
        onDropped: path => yours.opened(path)
    }
    WallpaperEditor {
        x: Tokens.settingsCardPad
        width: yours.width - 2 * Tokens.settingsCardPad
        visible: yours.editing !== ""
        path: yours.editing
        colours: yours.colours
        startStrength: yours.defaultStrength
        schemeName: yours.schemeName
        onCancelled: yours.cancelled()
        onUsed: strength => yours.used(yours.editing, strength)
    }
}
