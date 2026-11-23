pragma ComponentBehavior: Bound
import QtQuick

Column {
    id: list

    property var choices: []
    property string chosen
    signal picked(string key)

    Repeater {
        model: list.choices
        ListRow {
            id: row
            required property var modelData
            objectName: "choice." + modelData.key
            padX: Tokens.pad
            selected: modelData.key === list.chosen
            onClicked: if (!row.selected) list.picked(row.modelData.key)
            Txt {
                role: row.selected ? "strong" : ""
                text: row.modelData.name
            }
        }
    }
}
