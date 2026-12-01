pragma ComponentBehavior: Bound
import QtQuick

Item {
    id: face

    required property string initials
    required property color tone
    property color service: "transparent"

    width: 38
    height: 38

    RoundedBox {
        anchors.fill: parent
        radius: width / 2
        color: face.tone
        DeskText {
            anchors.centerIn: parent
            font.weight: Font.DemiBold
            color: Theme.bg
            text: face.initials
        }
    }
    RoundedBox {
        visible: face.service.a > 0
        x: face.width - 13
        y: face.height - 13
        width: 15
        height: 15
        radius: width / 2
        color: Theme.bg
        RoundedBox {
            anchors.centerIn: parent
            width: 9
            height: 9
            radius: width / 2
            color: face.service
        }
    }
}
