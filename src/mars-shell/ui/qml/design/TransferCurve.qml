pragma ComponentBehavior: Bound
import QtQuick

Item {
    id: graph
    property var points: []
    property real quietest: -60
    property real loudest: 12

    readonly property var gridDb: [-48, -36, -24, -12, 0]
    readonly property real lineWidth: 1.5

    implicitHeight: 140

    function xOf(db: real): real {
        return width * (db - quietest) / -quietest
    }
    function yOf(db: real): real {
        return height * (1 - (Math.max(quietest, Math.min(loudest, db)) - quietest) / (loudest - quietest))
    }

    onPointsChanged: canvas.requestPaint()
    Connections {
        target: Theme
        function onChanged() { canvas.requestPaint() }
    }

    Canvas {
        id: canvas
        anchors.fill: parent
        renderTarget: Canvas.Image
        antialiasing: true
        onWidthChanged: requestPaint()
        onHeightChanged: requestPaint()

        onPaint: {
            const ctx = getContext("2d")
            const rgba = (c, a) => Qt.rgba(c.r, c.g, c.b, a)
            ctx.reset()
            ctx.lineWidth = 1
            ctx.strokeStyle = rgba(Theme.fg, Tokens.divider)
            for (const db of graph.gridDb) {
                const x = Math.round(graph.xOf(db)) + 0.5
                const y = Math.round(graph.yOf(db)) + 0.5
                ctx.beginPath()
                ctx.moveTo(x, 0)
                ctx.lineTo(x, graph.height)
                ctx.moveTo(0, y)
                ctx.lineTo(graph.width, y)
                ctx.stroke()
            }
            ctx.setLineDash([2, 3])
            ctx.beginPath()
            ctx.moveTo(graph.xOf(graph.quietest), graph.yOf(graph.quietest))
            ctx.lineTo(graph.xOf(0), graph.yOf(0))
            ctx.stroke()
            ctx.setLineDash([])
            const n = graph.points.length
            if (n < 2)
                return
            ctx.beginPath()
            for (let i = 0; i < n; ++i)
                ctx.lineTo(graph.width * i / (n - 1), graph.yOf(graph.points[i]))
            ctx.lineWidth = graph.lineWidth
            ctx.strokeStyle = Theme.accent
            ctx.stroke()
        }
    }

    Txt {
        x: 3
        y: graph.height - implicitHeight
        text: "in"
        font.pixelSize: Tokens.caption
        color: Theme.alpha(Theme.fg, Tokens.tertiaryAlpha)
    }
    Txt {
        x: 3
        y: 0
        text: "out"
        font.pixelSize: Tokens.caption
        color: Theme.alpha(Theme.fg, Tokens.tertiaryAlpha)
    }
}
