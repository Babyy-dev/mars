pragma ComponentBehavior: Bound
import QtQuick

Group {
    id: section

    required property var schemes
    required property string chosen
    required property string pending
    signal picked(string id)

    readonly property real inner: width - 2 * Tokens.settingsCardPad
    readonly property int fitting: Math.max(1, Math.floor((inner + Tokens.fieldGap) / (Tokens.schemeCardWidth + Tokens.fieldGap)))
    readonly property int columns: fitting > 1 && lastRowShare(fitting - 1) > lastRowShare(fitting) ? fitting - 1 : fitting

    function lastRowShare(count: int): real {
        const left = schemes.length % count
        return left === 0 ? 1 : left / count
    }

    Grid {
        x: Tokens.settingsCardPad
        topPadding: Tokens.settingsCardPad
        bottomPadding: Tokens.settingsCardPad
        columns: section.columns
        spacing: Tokens.fieldGap
        Repeater {
            model: section.schemes
            SchemeCard {
                required property var modelData
                width: (section.inner - (section.columns - 1) * Tokens.fieldGap) / section.columns
                name: modelData.name
                colors: modelData.colors
                chosen: modelData.id === section.chosen
                busy: modelData.id === section.pending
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
