pragma ComponentBehavior: Bound
import QtQuick
import Mars.Calculator

Glass {
    id: card

    required property Completion completion

    visible: completion.suggestions.length > 0
    height: implicitHeight
    padded: true
    ground: 1

    Column {
        width: card.width - 2 * (card.inset + card.hairline)

        Repeater {
            model: card.completion.suggestions

            WordRow {
                id: row
                required property suggestion modelData
                required property int index
                selected: row.index === card.completion.chosen
                title: row.modelData.name
                sub: row.modelData.title
                caption: row.modelData.group
                onClicked: card.completion.accept(row.index)
            }
        }
    }
}
