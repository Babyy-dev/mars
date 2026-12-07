pragma ComponentBehavior: Bound
import QtQuick

Flow {
    id: suggestions

    property list<string> names
    signal picked(string name)

    width: parent ? parent.width : implicitWidth
    spacing: Tokens.controlGap

    Repeater {
        model: suggestions.names
        PillButton {
            required property string modelData
            objectName: "fingerprint.suggestion." + modelData
            text: modelData
            onClicked: suggestions.picked(modelData)
        }
    }
}
