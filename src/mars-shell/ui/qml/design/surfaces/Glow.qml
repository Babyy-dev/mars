pragma ComponentBehavior: Bound
import QtQuick

ShaderEffect {
    id: glow
    property rect box
    property real radius: 0
    property var layers: []

    function layerColor(i: int): color { return layers.length > i ? layers[i][0] : "transparent" }
    function layerShape(i: int): vector4d {
        const l = layers.length > i ? layers[i] : null
        return l ? Qt.vector4d(l[1], l[2], l[3], l[4]) : Qt.vector4d(0, 0, 0, 0)
    }
    property size size: Qt.size(width, height)
    property point boxOrigin: Qt.point(box.x, box.y)
    property size boxSize: Qt.size(box.width, box.height)
    property color color1: layerColor(0)
    property vector4d shape1: layerShape(0)
    property color color2: layerColor(1)
    property vector4d shape2: layerShape(1)
    property color color3: layerColor(2)
    property vector4d shape3: layerShape(2)
    fragmentShader: "qrc:/shaders/glow.frag.qsb"
}
