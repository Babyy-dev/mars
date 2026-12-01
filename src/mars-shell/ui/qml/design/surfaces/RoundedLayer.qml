pragma ComponentBehavior: Bound
import QtQuick

Item {
    id: box

    property real radius: Concentric.largest
    property alias color: ground.color

    Concentric.minimum: Tokens.control
    Concentric.radius: box.radius
    layer.enabled: true
    PixelSnap.active: true
    layer.effect: ShaderEffect {
        property size size: Qt.size(box.width, box.height)
        property real radius: box.radius
        fragmentShader: "qrc:/shaders/round.frag.qsb"
    }

    Rectangle {
        id: ground
        anchors.fill: parent
        color: Theme.bg
    }
}
