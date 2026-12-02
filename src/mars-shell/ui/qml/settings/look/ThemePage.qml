pragma ComponentBehavior: Bound
import QtQuick

SettingsPage {
    id: page
    titled: false

    required property var theme
    required property bool trying
    required property var schemes
    required property string schemeId
    required property var scheme
    required property list<string> recolourCollections

    readonly property var wallpaper: wallpaperTopic.data

    readonly property string accentRole: theme.accent === "accent" ? "" : (theme.accent ?? "")
    readonly property real strength: wallpaper.strength ?? Tokens.recolourStrength
    readonly property list<string> colours: theme.palette ?? []
    readonly property bool shownRecoloured: wallpaper.busy === true && wallpaper.recolour === true && wallpaper.follow !== false

    function attempt(verb: string, args: var, then: var): void {
        const send = () => run(verb, args, then)
        if (trying)
            send()
        else
            preview.freeze(send)
    }
    function tryScheme(id: string): void {
        const name = schemes.find(entry => entry.id === id)?.name ?? id
        schemePick.choose(id, (scheme, done) => page.attempt("theme.try", { scheme: scheme, wallpaper: true }, (ok, reply) => {
            done(ok, reply)
            if (reply.wallpaper === "unavailable")
                page.showFailure("theme.try", `Wallpapers for ${name} are unavailable right now`)
        }))
    }
    function tryAccent(role: string): void {
        accentPick.choose(role, (accent, done) => page.attempt("theme.try", { accent: accent }, done))
    }
    function tryPicture(picture: var, strength: real): void {
        const key = picture.url ?? picture.path ?? ""
        tryingPicture.run(key, done => page.attempt("wallpaper.try", Object.assign({ strength: strength }, picture), done))
    }

    HeldPick { id: schemePick; inEffect: page.schemeId }
    HeldPick { id: accentPick; inEffect: page.accentRole }
    InFlight { id: tryingPicture }
    Topic { id: wallpaperTopic; name: "wallpaper" }

    head: PreviewSection {
        id: preview
        width: parent.width
        previewHeight: Math.round(page.height * Tokens.previewShare)
        title: page.title
        glyph: page.glyph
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
    Header { text: "Colour scheme"; first: true }
    SchemeSection {
        schemes: page.schemes
        pick: schemePick
        onPicked: id => page.tryScheme(id)
    }
    Gap { wide: false }
    AccentRow {
        visible: page.scheme !== null
        colors: page.scheme ? page.scheme.colors : ({})
        pick: accentPick
        onPicked: role => page.tryAccent(role)
    }

    Header { text: "Wallpaper"; above: Tokens.groupGap }
    WallpaperSection {
        id: wallpapers
        scheme: page.scheme
        recolourCollections: page.recolourCollections
        colours: page.colours
        strength: page.strength
        wallpaper: page.wallpaper
        pictureTry: tryingPicture
        box: page.scroller
        run: page.run
        onChosen: (picture, strength) => page.tryPicture(picture, strength)
    }
}
