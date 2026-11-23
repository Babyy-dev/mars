pragma ComponentBehavior: Bound
import QtQuick

Item {
    id: lifted

    required property LiveCapture capture
    required property string key
    property real radius: 0
    readonly property real see: 0.92

    Shadow {
        card: lifted
        radius: lifted.radius
        layers: Tokens.shadowLifted
        room: Tokens.shadowLiftedRoom
    }
    LivePicture {
        anchors.fill: parent
        opacity: lifted.see
        capture: lifted.capture
        key: lifted.key
        radius: lifted.radius
    }
}
