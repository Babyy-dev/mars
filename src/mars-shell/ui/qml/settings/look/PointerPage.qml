pragma ComponentBehavior: Bound
import QtQuick

SettingsPage {
    id: page

    readonly property var pointer: pointerTopic.data
    readonly property var themes: pointer.themes ?? []
    readonly property var inEffect: pointer.in_effect ?? ({})
    readonly property var shown: asked ?? inEffect
    readonly property var shownTheme: themes.find(theme => theme.id === shown.theme) ?? null
    readonly property list<string> firstDot: shownTheme ? shownTheme.colours[0].dot : []
    readonly property bool customShown: shown.colour === "custom" && shownTheme !== null
    readonly property int smallest: 24
    readonly property int largest: 96
    readonly property int sizeShown: sizeAsked > 0 ? sizeAsked : (inEffect.size ?? smallest)
    readonly property var shake: windowsTopic.data.shake ?? ({})
    readonly property bool shakeInstalled: !!shake.installed
    readonly property var press: windowsTopic.data.press ?? ({})
    readonly property bool pressInstalled: !!press.installed
    property var asked: null
    property int sizeAsked: 0
    property real sizeHeld: 0
    property int tries: 0

    function attempt(change: var, settled: var): void {
        const mine = ++tries
        error = ""
        Core.call("pointer.try", change, (ok, reply) => {
            settled()
            if (!ok && mine === page.tries)
                page.error = page.failure(reply)
        })
    }
    function tryLook(look: var): void {
        asked = look
        attempt(look, () => {
            if (page.asked === look)
                page.asked = null
        })
    }
    function tryColour(theme: string, colour: string): void {
        if (theme === shown.theme && colour === shown.colour)
            return
        if (colour !== "custom") {
            tryLook({ theme: theme, colour: colour })
            return
        }
        const dot = themes.find(entry => entry.id === theme).colours[0].dot
        const keeps = shown.colour === "custom"
        tryLook({ theme: theme, colour: "custom", fill: keeps ? shown.fill : dot[0], outline: keeps ? shown.outline : dot[1] })
    }
    function tryCustom(fill: string, outline: string): void {
        if (fill === shown.fill && outline === shown.outline)
            return
        tryLook({ theme: shown.theme, colour: "custom", fill: fill, outline: outline })
    }
    function hexOf(picked: color): string {
        return picked.toString().toUpperCase()
    }
    function previewSize(size: real): void {
        sizeHeld = size
        sizeRest.restart()
    }
    function trySize(): void {
        sizeRest.stop()
        const size = Math.round(sizeHeld)
        sizeHeld = 0
        if (size === 0 || size === sizeShown)
            return
        sizeAsked = size
        attempt({ size: size }, () => {
            if (page.sizeAsked === size)
                page.sizeAsked = 0
        })
    }
    function openRepo(repo: string): void {
        Launch.call("spawn.open", { uri: "https://github.com/" + repo }, (ok, reply) => {
            if (!ok)
                page.error = page.failure(reply)
        })
    }

    Topic { id: pointerTopic; name: "pointer" }
    Topic { id: windowsTopic; name: "windows" }
    aside: Menu { id: pageMenu }

    Header { x: page.inset; width: page.contentWidth; text: "Themes"; first: true }
    PointerThemes {
        x: page.inset
        width: page.contentWidth
        themes: page.themes
        shown: page.shown
        building: page.pointer.busy ?? ({})
        viewTop: page.scroller.flick.contentY - y
        viewBottom: page.scroller.flick.contentY + page.scroller.flick.height - y
        onPicked: (theme, colour) => page.tryColour(theme, colour)
        onOpened: repo => page.openRepo(repo)
    }

    Header {
        x: page.inset
        width: page.contentWidth
        text: "Custom colours"
        above: Tokens.groupGap
        visible: page.customShown
        trail: Component {
            Button {
                kind: "link"
                text: "Reset"
                onClicked: page.tryCustom(page.firstDot[0], page.firstDot[1])
            }
        }
    }
    SettingsGroup {
        x: page.inset
        width: page.contentWidth
        visible: page.customShown
        SettingsRow {
            title: "Fill"
            trail: Component {
                ColourPicker {
                    menu: pageMenu
                    colour: page.shown.fill ?? Theme.fg
                    tip: "Fill"
                    onPicked: picked => page.tryCustom(page.hexOf(picked), page.shown.outline)
                }
            }
        }
        SettingsRow {
            title: "Outline"
            trail: Component {
                ColourPicker {
                    menu: pageMenu
                    colour: page.shown.outline ?? Theme.bg
                    tip: "Outline"
                    onPicked: picked => page.tryCustom(page.shown.fill, page.hexOf(picked))
                }
            }
        }
    }

    Gap {}
    Timer {
        id: sizeRest
        interval: Tokens.pointerSizeRestMs
        onTriggered: Core.send("pointer.preview", { size: Math.round(page.sizeHeld) })
    }
    SettingsGroup {
        x: page.inset
        width: page.contentWidth
        SliderRow {
            id: sizeRow
            title: "Size"
            from: page.smallest
            to: page.largest
            step: 1
            position: page.sizeShown
            value: `${Math.round(sizeRow.dragging ? sizeRow.shownPosition : page.sizeShown)} px`
            onSlid: size => page.previewSize(size)
            onReleased: page.trySize()
        }
        SettingsRow {
            title: "Shake pointer to find it"
            sub: page.shakeInstalled || !windowsTopic.ready
                ? "Shake the mouse or touchpad quickly and the pointer grows for a moment."
                : "The mars-shake plugin isn't loaded in Hyprland."
            enabled: page.shakeInstalled
            trail: Component {
                Switch {
                    checked: !!page.shake.on
                    act: (on, done) => page.run("windows.set", { shake: on }, done)
                }
            }
        }
        SettingsRow {
            title: "Press in where you click"
            sub: page.pressInstalled || !windowsTopic.ready
                ? "A window gives a little under the pointer when you click or tap it, then springs back."
                : "The mars-press plugin isn't loaded in Hyprland."
            enabled: page.pressInstalled
            trail: Component {
                Switch {
                    checked: !!page.press.on
                    act: (on, done) => page.run("windows.set", { press: on }, done)
                }
            }
        }
    }
    Gap { height: Tokens.settingsPaneBottom + Tokens.saveBarRoom }
}
