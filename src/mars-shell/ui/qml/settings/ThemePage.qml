pragma ComponentBehavior: Bound
import QtQuick

Item {
    id: page

    required property var theme
    required property var schemes
    required property list<string> recolourCollections

    readonly property list<string> roleOrder: ["bg", "bg_alt", "surface", "overlay", "fg", "fg_alt", "fg_bright", "teal", "accent", "accent_alt", "accent_dim", "comment", "red", "orange", "yellow", "green", "purple"]
    readonly property real contentWidth: Math.min(width - 2 * Tokens.settingsPaneX, Tokens.settingsContentMax)
    readonly property real inset: Math.round((width - contentWidth) / 2)
    readonly property var wallpaper: wallpaperTopic.data
    readonly property bool trying: theme.trying === true

    property string pendingScheme
    property string pendingAccent: "-"
    property bool saving: false
    property string error

    readonly property string schemeId: theme.scheme ?? ""
    readonly property var scheme: schemes.find(entry => entry.id === schemeId) ?? null
    readonly property string accentRole: theme.accent === "accent" ? "" : (theme.accent ?? "")
    readonly property real strength: wallpaper.strength ?? Tokens.recolourStrength
    readonly property list<string> colours: scheme ? coloursOf(scheme, accentRole) : []
    readonly property bool shownRecoloured: wallpaper.busy === true && wallpaper.recolour === true && wallpaper.follow !== false

    function coloursOf(entry: var, accent: string): list<string> {
        const accentAt = roleOrder.indexOf("accent")
        return entry.palette.map((hex, i) => i === accentAt && accent !== "" ? (entry.colors[accent] ?? hex) : hex)
    }
    function failure(reply: var): string {
        return reply.msg ?? reply.code ?? ""
    }
    function attempt(verb: string, args: var, then: var): void {
        error = ""
        const send = () => Core.call(verb, args, (ok, reply) => {
            if (then)
                then(reply)
            if (!ok)
                page.error = page.failure(reply)
        })
        if (trying)
            send()
        else
            preview.freeze(send)
    }
    function tryScheme(id: string): void {
        if (id === schemeId)
            return
        pendingScheme = id
        const name = schemes.find(entry => entry.id === id)?.name ?? id
        attempt("theme.try", { scheme: id, wallpaper: true }, reply => {
            page.pendingScheme = ""
            if (reply.wallpaper === "unavailable")
                page.error = `Wallpapers for ${name} are unavailable right now`
        })
    }
    function tryAccent(role: string): void {
        if (role === accentRole)
            return
        pendingAccent = role
        attempt("theme.try", { accent: role }, () => page.pendingAccent = "-")
    }
    function tryPicture(picture: var, strength: real): void {
        attempt("wallpaper.try", Object.assign({ recolour: picture.recolour, strength: strength }, picture.target), null)
    }
    function save(): void {
        saving = true
        Core.call("settings.save", {}, (ok, reply) => {
            page.saving = false
            if (!ok)
                page.error = page.failure(reply)
        })
    }
    function revert(): void {
        Core.call("settings.revert", {}, (ok, reply) => {
            if (!ok)
                page.error = page.failure(reply)
        })
    }


    Topic { id: wallpaperTopic; name: "wallpaper" }

    PreviewSection {
        id: preview
        x: page.inset
        y: Tokens.settingsPaneX
        width: page.contentWidth
        previewHeight: Math.round(page.height * Tokens.previewShare)
        scheme: page.scheme
        accentRole: page.accentRole
        colours: page.colours
        wallpaper: page.wallpaper
        recolour: page.shownRecoloured
        strength: page.strength
        comparing: page.trying
    }

    Txt {
        id: failure
        x: page.inset + Tokens.pad
        y: preview.y + preview.height
        width: page.contentWidth - 2 * Tokens.pad
        height: text !== "" ? implicitHeight : 0
        topPadding: Tokens.pad
        visible: text !== ""
        role: "error"
        wrapMode: Text.Wrap
        text: page.error
    }
    FadeEdges {
        y: failure.y + failure.height
        width: page.width
        height: page.height - y
        fade: Tokens.groupGap
        ScrollBox {
            id: list
            anchors.fill: parent
            maxHeight: height
            reach: Tokens.wallpaperReach
            onEndReached: wallpapers.nearEnd()

            Gap { height: Tokens.groupGap }
            Header { x: page.inset; width: page.contentWidth; text: "Colour scheme"; first: true }
            SchemeSection {
                x: page.inset
                width: page.contentWidth
                schemes: page.schemes
                chosen: page.pendingScheme !== "" ? page.pendingScheme : page.schemeId
                pending: page.pendingScheme
                onPicked: id => page.tryScheme(id)
            }
            Gap { wide: false }
            AccentRow {
                x: page.inset
                width: page.contentWidth
                visible: page.scheme !== null
                colors: page.scheme ? page.scheme.colors : ({})
                chosen: page.pendingAccent !== "-" ? page.pendingAccent : page.accentRole
                pending: page.pendingAccent
                onPicked: role => page.tryAccent(role)
            }

            Header { x: page.inset; width: page.contentWidth; text: "Wallpaper"; above: Tokens.groupGap }
            WallpaperSection {
                id: wallpapers
                x: page.inset
                width: page.contentWidth
                scheme: page.scheme
                recolourCollections: page.recolourCollections
                colours: page.colours
                strength: page.strength
                ownAccent: page.accentRole === ""
                wallpaper: page.wallpaper
                viewTop: list.flick.contentY - y
                viewBottom: list.flick.contentY + list.flick.height - y
                onChosen: (picture, strength) => page.tryPicture(picture, strength)
            }
            Gap { height: Tokens.settingsPaneBottom + Tokens.saveBarRoom }
        }
    }
}
