pragma ComponentBehavior: Bound
import QtQuick

Item {
    id: tabs

    required property var players
    signal picked(string id)

    readonly property bool several: players.length > 1
    visible: several
    implicitHeight: several ? Tokens.mediaTabsAbove + row.implicitHeight : 0

    Row {
        id: row
        y: Tokens.mediaTabsAbove
        anchors.horizontalCenter: parent.horizontalCenter
        spacing: Tokens.controlGap
        Repeater {
            model: tabs.players
            PillButton {
                required property var modelData
                required property int index
                objectName: "media.tab." + index
                text: modelData.tab
                active: modelData.active === true
                onClicked: tabs.picked(modelData.id)
            }
        }
    }
}
