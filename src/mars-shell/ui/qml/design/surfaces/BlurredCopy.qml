pragma ComponentBehavior: Bound
import QtQuick

Item {
    id: copy

    required property Item source
    property real sigma: 15
    property real shrink: 0.25
    property bool hidesSource: true
    readonly property alias texture: blurred
    readonly property size small: Qt.size(Math.max(1, Math.round(width * shrink)),
                                          Math.max(1, Math.round(height * shrink)))

    component Pass: ShaderEffect {
        required property var source
        required property size texelStep
        property real sigma: copy.sigma * copy.shrink
        width: copy.small.width
        height: copy.small.height
        visible: false
        fragmentShader: "qrc:/shaders/blur.frag.qsb"
    }

    ShaderEffectSource {
        id: shrunk
        sourceItem: copy.source
        hideSource: copy.hidesSource
        textureSize: copy.small
        smooth: true
        visible: false
    }
    Pass { id: across; source: shrunk; texelStep: Qt.size(1 / copy.small.width, 0) }
    ShaderEffectSource {
        id: acrossTexture
        sourceItem: across
        hideSource: true
        textureSize: copy.small
        smooth: true
        visible: false
    }
    Pass { id: down; source: acrossTexture; texelStep: Qt.size(0, 1 / copy.small.height) }
    ShaderEffectSource {
        id: blurred
        anchors.fill: parent
        sourceItem: down
        hideSource: true
        textureSize: copy.small
        smooth: true
    }
}
