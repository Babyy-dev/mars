pragma ComponentBehavior: Bound
import QtQuick

SettingsGroup {
    id: section

    required property var schemes
    required property HeldPick pick
    signal picked(string id)

    ChoiceGrid {
        id: grid
        x: Tokens.settingsCardPad
        width: section.width - 2 * Tokens.settingsCardPad
        topPadding: Tokens.settingsCardPad
        bottomPadding: Tokens.settingsCardPad
        count: section.schemes.length
        Repeater {
            model: section.schemes
            SchemeCard {
                required property var modelData
                width: grid.cardWidth
                name: modelData.name
                colors: modelData.colors
                chosen: modelData.id === section.pick.shown
                busy: section.pick.holds(modelData.id)
                onPicked: section.picked(modelData.id)
            }
        }
    }
    Txt {
        x: Tokens.settingsCardPad
        bottomPadding: Tokens.settingsCardPad
        visible: section.schemes.length === 0
        role: "empty"
        padding: 0
        text: "None yet"
    }
}
