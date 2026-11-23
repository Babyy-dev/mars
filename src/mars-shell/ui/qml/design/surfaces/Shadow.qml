pragma ComponentBehavior: Bound
import QtQuick

ShaderEffect {
    id: shadow

    property Item card: parent
    property real radius: Tokens.card
    property var layers: Tokens.shadow
    property var room: Tokens.shadowRoom

    x: -room[0]
    y: -room[1]
    width: card.width + 2 * room[0]
    height: card.height + room[1] + room[2]
    property size cardOrigin: Qt.size(room[0], room[1])
    property size cardSize: Qt.size(card.width, card.height)
    property size size: Qt.size(width, height)
    property vector3d layer1: Qt.vector3d(layers[0][0], layers[0][1], layers[0][2])
    property vector3d layer2: Qt.vector3d(layers[1][0], layers[1][1], layers[1][2])
    fragmentShader: "qrc:/shaders/shadow.frag.qsb"
}
