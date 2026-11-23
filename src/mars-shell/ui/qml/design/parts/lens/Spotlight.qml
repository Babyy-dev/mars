pragma ComponentBehavior: Bound
import QtQuick

ShaderEffect {
    property rect hole
    property real radius: 0
    property color shade: "black"
    property real aura: 0
    property real spin: 0
    property size size: Qt.size(width, height)
    property color aura0: Theme.red
    property color aura1: Theme.orange
    property color aura2: Theme.yellow
    property color aura3: Theme.green
    property color aura4: Theme.teal
    property color aura5: Theme.accentDim
    property color aura6: Theme.purple
    fragmentShader: "qrc:/shaders/spotlight.frag.qsb"
}
