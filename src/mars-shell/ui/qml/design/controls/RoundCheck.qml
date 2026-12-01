pragma ComponentBehavior: Bound
import QtQuick

Item {
    id: check

    property bool chosen: false
    property bool springs: true
    readonly property real natural: 18
    readonly property real side: Math.min(width, height)
    readonly property real ringWidth: 1.5
    readonly property real ringAlpha: 0.45
    readonly property real overgrow: 1.15
    readonly property real tickWidth: 2
    readonly property var tickPoints: [[0.28, 0.52], [0.44, 0.67], [0.73, 0.36]]

    implicitWidth: natural
    implicitHeight: natural

    function jumpTo(on: bool): void { fill.jump(on ? 1 : 0) }

    onChosenChanged: {
        if (springs)
            fill.target = chosen ? 1 : 0
        else
            jumpTo(chosen)
    }
    onSideChanged: tick.requestPaint()
    Component.onCompleted: fill.jump(chosen ? 1 : 0)

    Spring {
        id: fill
        feel: Tokens.springy(Feels.snap)
        onValueChanged: tick.requestPaint()
    }

    RoundedBox {
        anchors.centerIn: parent
        width: check.side - check.ringWidth
        height: width
        radius: width / 2
        color: "transparent"
        border.width: check.ringWidth
        border.color: Theme.alpha(Theme.fg, check.ringAlpha)
    }
    RoundedBox {
        readonly property real share: Math.max(0, Math.min(check.overgrow, fill.value))
        visible: fill.value > 0.001
        anchors.centerIn: parent
        width: check.side * share
        height: width
        radius: width / 2
        color: Theme.accent
    }
    Canvas {
        id: tick
        anchors.centerIn: parent
        width: check.side
        height: check.side
        visible: fill.value > 0.001
        onPaint: {
            const c = getContext("2d")
            c.reset()
            const s = check.side
            const light = Theme.accent.hslLightness > 0.6
            c.globalAlpha = Tokens.unit(fill.value)
            c.strokeStyle = light ? "black" : "white"
            c.lineWidth = check.tickWidth
            c.lineCap = "round"
            c.lineJoin = "round"
            c.beginPath()
            c.moveTo(check.tickPoints[0][0] * s, check.tickPoints[0][1] * s)
            for (const point of check.tickPoints.slice(1))
                c.lineTo(point[0] * s, point[1] * s)
            c.stroke()
        }
    }
}
