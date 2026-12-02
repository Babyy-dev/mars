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
    property point cropOrigin: Qt.point(0, 0)
    property size cropSize: Qt.size(1, 1)
    property DepthPose parallax: null
    property url depthMapSource
    readonly property bool depthMayChange: parallax !== null && (parallax.plain || !visible)
    property bool parallaxDrawn: false
    readonly property vector2d parallaxShift: parallaxDrawn ? parallax.offset : Qt.vector2d(0, 0)
    readonly property real parallaxPush: parallaxDrawn ? parallax.push : 0
    readonly property Item paletteStrip: strip
    readonly property Item depthMap: depth
    readonly property size depthMapSize: Qt.size(depth.implicitWidth, depth.implicitHeight)

    Image {
        id: strip
        visible: false
        smooth: false
        source: effect.colours.length ? "image://palette/" + effect.colours.map(hex => hex.replace("#", "")).join(",") : ""
    }
    Image {
        id: depth
        visible: false
        asynchronous: true
    }
    Binding {
        target: depth
        property: "source"
        value: effect.parallax?.moves ? effect.depthMapSource : ""
        when: effect.depthMayChange
        restoreMode: Binding.RestoreNone
    }
    Binding {
        target: effect
        property: "parallaxDrawn"
        value: depth.status === Image.Ready
        when: effect.depthMayChange
        restoreMode: Binding.RestoreNone
    }

    fragmentShader: "qrc:/shaders/recolour.frag.qsb"
}
