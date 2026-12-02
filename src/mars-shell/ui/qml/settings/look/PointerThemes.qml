pragma ComponentBehavior: Bound
import QtQuick

SettingsGroup {
    id: section

    required property var themes
    required property var shown
    required property var building
    required property ScrollBox box
    signal picked(string theme, string colour)
    signal opened(string repo)

    property var customThemes: ({})

    function lookOf(theme: var): var {
        return theme.id === shown.theme ? shown : { theme: theme.id, colour: theme.colours[0]?.id ?? "" }
    }
    function drawnOf(look: var): var {
        return look.colour === "custom" ? { theme: look.theme, fill: look.fill, outline: look.outline }
                                        : { theme: look.theme, colour: look.colour }
    }

    CoreReplies {
        id: drawings
        verb: "pointer.pictures"
        onArrived: (args, reply) => section.customThemes = Object.assign({}, section.customThemes, { [args.theme]: reply.custom === true })
    }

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
                AskWhenNear {
                    id: drawn
                    box: section.box
                    item: card
                    ahead: Tokens.pointerSeenAhead
                    from: drawings
                    args: section.drawnOf(section.lookOf(card.modelData))
                }
                width: grid.cardWidth
                name: card.modelData.name
                author: card.modelData.author
                colours: card.modelData.colours
                pictures: drawn.reply ?? ({})
                custom: section.customThemes[card.modelData.id] === true
                chosen: card.modelData.id === section.shown.theme
                chosenColour: section.shown.colour ?? ""
                busy: section.building.theme === card.modelData.id
                onPicked: if (!card.chosen) section.picked(card.modelData.id, card.modelData.colours[0].id)
                onColourPicked: id => section.picked(card.modelData.id, id)
                onOpened: section.opened(card.modelData.repo)
                onLost: drawn.lost()
                onLoaded: drawn.loaded()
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
