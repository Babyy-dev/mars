pragma ComponentBehavior: Bound
import QtQuick

SettingsGroup {
    id: section

    required property var themes
    required property var shown
    required property var building
    required property real viewTop
    required property real viewBottom
    signal picked(string theme, string colour)
    signal opened(string repo)
    signal seeAgain()

    property var pictures: ({})
    property var customThemes: ({})
    property var asked: ({})
    property var remade: ({})
    readonly property bool coreConnected: Core.connected

    function lookOf(theme: var): var {
        return theme.id === shown.theme ? shown : { theme: theme.id, colour: theme.colours[0]?.id ?? "" }
    }
    function keyOf(look: var): string {
        return look.colour === "custom" ? `${look.theme}/custom/${look.fill}/${look.outline}` : `${look.theme}/${look.colour}`
    }
    function ask(look: var): void {
        const key = keyOf(look)
        if (pictures[key] || asked[key])
            return
        asked[key] = true
        const drawn = look.colour === "custom" ? { theme: look.theme, fill: look.fill, outline: look.outline }
                                               : { theme: look.theme, colour: look.colour }
        Core.call("pointer.pictures", drawn, (ok, reply) => {
            delete section.asked[key]
            if (!ok)
                return
            section.pictures = Object.assign({}, section.pictures, { [key]: reply })
            section.customThemes = Object.assign({}, section.customThemes, { [look.theme]: reply.custom === true })
        })
    }
    function askAgain(look: var): void {
        const key = keyOf(look)
        if (remade[key])
            return
        remade[key] = true
        const kept = Object.assign({}, pictures)
        delete kept[key]
        pictures = kept
        ask(look)
    }

    onCoreConnectedChanged: if (coreConnected) seeAgain()

    ChoiceGrid {
        id: grid
        x: Tokens.settingsCardPad
        width: section.width - 2 * Tokens.settingsCardPad
        topPadding: Tokens.settingsCardPad
        bottomPadding: Tokens.settingsCardPad
        count: section.themes.length
        Repeater {
            model: section.themes
            PointerCard {
                id: card
                required property var modelData
                readonly property var look: section.lookOf(card.modelData)
                readonly property string lookKey: section.keyOf(card.look)
                readonly property real sectionY: grid.y + card.y
                readonly property bool inView: card.sectionY < section.viewBottom + Tokens.pointerSeenAhead
                                               && card.sectionY + card.height > section.viewTop - Tokens.pointerSeenAhead
                function seen(): void {
                    if (card.inView)
                        section.ask(card.look)
                }
                onInViewChanged: card.seen()
                onLookKeyChanged: card.seen()
                Component.onCompleted: card.seen()
                Connections {
                    target: section
                    function onSeeAgain() {
                        card.seen()
                    }
                }
                width: grid.cardWidth
                name: card.modelData.name
                author: card.modelData.author
                colours: card.modelData.colours
                pictures: section.pictures[card.lookKey] ?? ({})
                custom: section.customThemes[card.modelData.id] === true
                chosen: card.modelData.id === section.shown.theme
                chosenColour: section.shown.colour ?? ""
                busy: section.building.theme === card.modelData.id
                onPicked: if (!card.chosen) section.picked(card.modelData.id, card.modelData.colours[0].id)
                onColourPicked: id => section.picked(card.modelData.id, id)
                onOpened: section.opened(card.modelData.repo)
                onLost: section.askAgain(card.look)
            }
        }
    }
    Txt {
        x: Tokens.settingsCardPad
        bottomPadding: Tokens.settingsCardPad
        visible: section.themes.length === 0
        role: "empty"
        padding: 0
        text: "None yet"
    }
}
