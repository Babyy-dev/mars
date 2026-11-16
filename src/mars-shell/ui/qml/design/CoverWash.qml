pragma ComponentBehavior: Bound
import QtQuick

Item {
    id: wash

    property url source
    property real clock: 0
    readonly property bool ready: cover.status === Image.Ready

    readonly property int sourceSide: 64
    readonly property real saturation: 1.6
    readonly property real meanCap: 0.35
    readonly property real sigma: 22 / 160
    readonly property var layers: [[1.6, 2.5, 0.05, 0.0], [0.95, -4.0, 0.22, 2.1], [0.65, 6.0, 0.3, 4.2], [0.4, -8.0, 0.35, 5.5]]
    readonly property var drift: [0.07, 0.05]
    readonly property int turnPerPhase: 60

    component Washed: ShaderEffect {
        required property real soft
        width: wash.sourceSide
        height: wash.sourceSide
        property var source: coverTexture
        property real dark: Theme.dark ? 1 : 0
        property real saturation: wash.saturation
        property real meanCap: wash.meanCap
        property real sigma: wash.sigma
        fragmentShader: "qrc:/shaders/coverwash.frag.qsb"
    }

    Image {
        id: cover
        width: wash.sourceSide
        height: wash.sourceSide
        source: wash.source
        sourceSize: Qt.size(wash.sourceSide, wash.sourceSide)
        fillMode: Image.PreserveAspectCrop
        asynchronous: true
    }
    ShaderEffectSource { id: coverTexture; sourceItem: cover; hideSource: true; mipmap: true; visible: false }

    Washed { id: whole; soft: 0 }
    Washed { id: rounded; soft: 1 }
    ShaderEffectSource { id: wholeTexture; sourceItem: whole; hideSource: true; smooth: true; visible: false }
    ShaderEffectSource { id: roundedTexture; sourceItem: rounded; hideSource: true; smooth: true; visible: false }

    Repeater {
        model: wash.ready ? wash.layers.length : 0
        ShaderEffect {
            required property int index
            readonly property var shape: wash.layers[index]
            readonly property real side: Math.max(wash.width, wash.height) * shape[0]
            readonly property real swirl: wash.clock * (index + 1)
            property var source: index === 0 ? wholeTexture : roundedTexture
            width: side
            height: side
            x: wash.width / 2 + shape[2] * wash.width * Math.sin(swirl * wash.drift[0] + shape[3]) - side / 2
            y: wash.height / 2 + shape[2] * wash.height * Math.cos(swirl * wash.drift[1] + shape[3]) - side / 2
            rotation: shape[3] * wash.turnPerPhase + wash.clock * shape[1]
        }
    }
}
