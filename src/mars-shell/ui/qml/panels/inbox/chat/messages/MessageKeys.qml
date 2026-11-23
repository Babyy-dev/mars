pragma ComponentBehavior: Bound
import QtQuick

Column {
    id: keys

    property var keys: []
    signal pressed(int row, int column)

    spacing: Tokens.chatMarkGap

    Repeater {
        model: keys.keys
        delegate: Row {
            id: line
            required property var modelData
            required property int index
            spacing: Tokens.chatMarkGap
            Repeater {
                model: line.modelData
                delegate: PillButton {
                    id: key
                    required property var modelData
                    required property int index
                    readonly property string url: modelData[1] ?? ""
                    width: (keys.width - (line.modelData.length - 1) * line.spacing) / line.modelData.length
                    large: true
                    text: modelData[0] ?? ""
                    tip: url
                    onClicked: url !== "" ? Launch.call("spawn.open", { uri: url }, Core.logged("inbox: open a button's link"))
                                          : keys.pressed(line.index, key.index)
                }
            }
        }
    }
}
