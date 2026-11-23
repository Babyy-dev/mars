pragma ComponentBehavior: Bound
import QtQuick

Row {
    id: combos

    required property var combos

    spacing: Tokens.iconGap

    Repeater {
        model: combos.combos
        Row {
            id: combo
            required property var modelData
            required property int index
            spacing: Tokens.iconGap
            Txt {
                anchors.verticalCenter: parent.verticalCenter
                visible: combo.index > 0
                role: "caption"
                text: "or"
            }
            Row {
                anchors.verticalCenter: parent.verticalCenter
                spacing: Tokens.keycapGap
                Repeater {
                    model: combo.modelData
                    Keycap {
                        required property string modelData
                        text: modelData
                    }
                }
            }
        }
    }
}
