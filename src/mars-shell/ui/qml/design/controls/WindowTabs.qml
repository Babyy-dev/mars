pragma ComponentBehavior: Bound
import QtQuick

Item {
    id: bar
    property string title
    property var tabs: []
    property string current
    signal picked(string key)
    width: parent ? parent.width : implicitWidth
    height: Tokens.appTop + Math.max(heading.implicitHeight, tabRow.implicitHeight) + Tokens.appTopbarBelow
    Txt { id: heading; x: Tokens.appSide; y: Tokens.appTop; role: "headline"; text: bar.title }
    Row {
        id: tabRow
        anchors.right: parent.right
        anchors.rightMargin: Tokens.appSide
        y: Tokens.appTop + (heading.implicitHeight - height) / 2
        spacing: Tokens.controlGap
        Repeater {
            model: bar.tabs
            PillButton {
                required property var modelData
                objectName: "tab." + modelData[0]
                text: modelData[1]
                active: bar.current === modelData[0]
                onClicked: bar.picked(modelData[0])
            }
        }
    }
}
