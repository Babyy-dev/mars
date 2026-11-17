pragma ComponentBehavior: Bound
import QtQuick

ShaderEffect {
    id: tile

    property bool running: false
    property string title
    property string sub
    readonly property real textInset: 14
    property real time: 0
    property real radius: Tokens.inner
    property size size: Qt.size(width, height)
    property color accent: Theme.accent
    property color green: Theme.green
    property color bg: Theme.bg
    readonly property real cycle: Tokens.flowCycleMs / 1000

    fragmentShader: "qrc:/shaders/flow.frag.qsb"

    Column {
        x: tile.textInset
        anchors.bottom: parent.bottom
        anchors.bottomMargin: tile.textInset
        width: tile.width - 2 * tile.textInset
        StageLabel {
            width: parent.width
            font.pixelSize: Tokens.heroText
            font.weight: Font.Bold
            text: tile.title
        }
        StageLabel {
            width: parent.width
            visible: text !== ""
            quiet: true
            font.pixelSize: Tokens.secondary
            text: tile.sub
        }
    }

    UniformAnimator {
        target: tile
        uniform: "time"
        from: tile.time
        to: tile.time + tile.cycle
        duration: Tokens.flowCycleMs
        loops: Animation.Infinite
        running: tile.running
    }
}
