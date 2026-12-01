pragma ComponentBehavior: Bound
import QtQuick

ShaderEffect {
    id: tile

    property bool running: false
    property string title
    property string sub
    readonly property real textInset: 14
    property real time: 0
    Concentric.minimum: Tokens.control
    property real radius: Concentric.largest
    property size size: Qt.size(width, height)
    property color accent: Theme.accent
    property color green: Theme.green
    property color bg: Theme.bg
    property point pointer: Qt.point(pointerX.value, pointerY.value)
    property point stir: Qt.point(pointerX.speed, pointerY.speed)
    readonly property real cycle: Tokens.flowCycleMs / 1000

    fragmentShader: "qrc:/shaders/flow.frag.qsb"

    HoverHandler {
        id: hover
        enabled: tile.running && !Tokens.reducedMotion

        function follow() {
            pointerX.target = hover.point.position.x
            pointerY.target = hover.point.position.y
        }

        onHoveredChanged: {
            if (!hovered)
                return
            if (!pointerX.running)
                pointerX.jump(point.position.x)
            if (!pointerY.running)
                pointerY.jump(point.position.y)
            follow()
        }
        onPointChanged: {
            if (hovered)
                follow()
        }
    }

    Spring { id: pointerX; feel: Feels.track }
    Spring { id: pointerY; feel: Feels.track }

    Column {
        x: tile.textInset
        anchors.bottom: parent.bottom
        anchors.bottomMargin: tile.textInset
        width: tile.width - 2 * tile.textInset
        StageLabel {
            width: parent.width
            size: Tokens.heroText
            font.weight: Font.Bold
            text: tile.title
        }
        StageLabel {
            width: parent.width
            visible: text !== ""
            quiet: true
            size: Tokens.secondary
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
