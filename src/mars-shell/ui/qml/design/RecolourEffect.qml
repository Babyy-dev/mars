pragma ComponentBehavior: Bound
import QtQuick

ShaderEffect {
    id: effect

    required property Item source
    property list<string> colours: []
    property real strength: Tokens.recolourStrength
    property real from: 0
    property real radius: Tokens.control
    property size size: Qt.size(width, height)
    readonly property Item paletteStrip: strip

    Image {
        id: strip
        visible: false
        smooth: false
        source: effect.colours.length ? "image://palette/" + effect.colours.map(hex => hex.replace("#", "")).join(",") : ""
    }

    fragmentShader: "qrc:/shaders/recolour.frag.qsb"
}
