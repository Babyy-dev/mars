pragma ComponentBehavior: Bound
import QtQuick

Rectangle {
    id: box

    radius: Tokens.inner
    color: Theme.bg
    layer.enabled: true
    PixelSnap.active: true
    layer.effect: ShaderEffect {
        property size size: Qt.size(box.width, box.height)
        property real radius: box.radius
        fragmentShader: "qrc:/shaders/round.frag.qsb"
    }
}
