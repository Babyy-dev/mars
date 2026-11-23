pragma ComponentBehavior: Bound
import QtQuick

ShaderEffect {
    property real radius: 0
    property real thickness: 1
    property color color: Theme.fg
    property size size: Qt.size(width, height)
    fragmentShader: "qrc:/shaders/ring.frag.qsb"
}
