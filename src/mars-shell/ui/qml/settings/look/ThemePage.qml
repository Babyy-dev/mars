pragma ComponentBehavior: Bound
import QtQuick

SettingsPage {
    id: page
    titled: false

    required property var theme
    required property var schemes
    required property list<string> recolourCollections

    readonly property list<string> roleOrder: ["bg", "bg_alt", "surface", "overlay", "fg", "fg_alt", "fg_bright", "teal", "accent", "accent_alt", "accent_dim", "comment", "red", "orange", "yellow", "green", "purple"]
    readonly property var wallpaper: wallpaperTopic.data
    readonly property bool trying: theme.trying === true

    property string pendingScheme
    property string pendingAccent: "-"
    property string pendingPicture
    property bool saving: false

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
    function attempt(verb: string, args: var, then: var): void {
        const send = () => run(verb, args, then)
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
        attempt("theme.try", { scheme: id, wallpaper: true }, (ok, reply) => {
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
        const key = picture.target.url ?? picture.target.path ?? ""
        if (key === pendingPicture)
            return
        pendingPicture = key
        attempt("wallpaper.try", Object.assign({ recolour: picture.recolour, strength: strength }, picture.target), () => {
            if (page.pendingPicture === key)
                page.pendingPicture = ""
        })
    }
    function save(): void {
        saving = true
        run("settings.save", {}, () => page.saving = false)
    }
    function revert(): void {
        run("settings.revert", {}, null)
    }

    Topic { id: wallpaperTopic; name: "wallpaper" }

    head: PreviewSection {
        id: preview
        x: page.inset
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
        pending: page.pendingPicture
        viewTop: page.scroller.flick.contentY - y
        viewBottom: page.scroller.flick.contentY + page.scroller.flick.height - y
        onChosen: (picture, strength) => page.tryPicture(picture, strength)
    }
    Gap { height: Tokens.settingsPaneBottom + Tokens.saveBarRoom }
}
