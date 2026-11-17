pragma ComponentBehavior: Bound
import QtQuick

Item {
    id: graph
    property var points: []
    property real lowest: 20
    property real highest: 20000
    property real spanDb: 18
    property var marks: []
    property int chosen: -1
    signal picked(int index)
    signal moved(int index, real freq, real dbChange)
    signal added(real freq, real db)
    property bool addable: false
    property bool following: false
    property var drawn: []
    property var morphFrom: []

    readonly property var gridHz: [100, 1000, 10000]
    readonly property int markSize: 8
    readonly property int markHit: 22
    readonly property real lineWidth: 1.5
    readonly property real fillAlpha: 0.12

    implicitHeight: 112

    function xOf(freq: real): real {
        return width * Math.log(freq / lowest) / Math.log(highest / lowest)
    }
    function yOf(db: real): real {
        return height / 2 - Math.max(-1, Math.min(1, db / spanDb)) * (height / 2 - markSize)
    }
    function freqAt(x: real): real {
        return lowest * Math.pow(highest / lowest, Tokens.unit(x / width))
    }
    function dbAt(y: real): real {
        return Math.max(-1, Math.min(1, (height / 2 - y) / (height / 2 - markSize))) * spanDb
    }

    function draw(): void {
        drawn = morphFrom.length === points.length ? points.map((db, i) => morphFrom[i] + (db - morphFrom[i]) * morph.value) : points
        canvas.requestPaint()
    }
    onPointsChanged: {
        if (following || drawn.length !== points.length) {
            morphFrom = []
            morph.jump(1)
            draw()
            return
        }
        morphFrom = drawn
        morph.jump(0)
        morph.target = 1
    }
    Spring {
        id: morph
        feel: Feels.glide
        onValueChanged: graph.draw()
    }
    onSpanDbChanged: canvas.requestPaint()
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
            const mid = Math.round(graph.height / 2) + 0.5
            ctx.reset()
            ctx.lineWidth = 1
            ctx.strokeStyle = rgba(Theme.fg, Tokens.divider)
            for (const freq of graph.gridHz) {
                const x = Math.round(graph.xOf(freq)) + 0.5
                ctx.beginPath()
                ctx.moveTo(x, 0)
                ctx.lineTo(x, graph.height)
                ctx.stroke()
            }
            ctx.beginPath()
            ctx.moveTo(0, mid)
            ctx.lineTo(graph.width, mid)
            ctx.stroke()
            const n = graph.drawn.length
            if (n < 2)
                return
            ctx.beginPath()
            for (let i = 0; i < n; ++i)
                ctx.lineTo(graph.width * i / (n - 1), graph.yOf(graph.drawn[i]))
            ctx.lineWidth = graph.lineWidth
            ctx.strokeStyle = Theme.accent
            ctx.stroke()
            ctx.lineTo(graph.width, mid)
            ctx.lineTo(0, mid)
            ctx.closePath()
            ctx.fillStyle = rgba(Theme.accent, graph.fillAlpha)
            ctx.fill()
        }
    }

    MouseArea {
        anchors.fill: parent
        enabled: graph.addable
        onDoubleClicked: mouse => graph.added(graph.freqAt(mouse.x), graph.dbAt(mouse.y))
    }

    Repeater {
        model: graph.marks.length
        Item {
            id: mark
            required property int index
            readonly property var at: graph.marks[index]
            readonly property bool held: hold.pressed
            property point heldAt
            readonly property real restX: graph.xOf(at.freq)
            readonly property real restY: graph.yOf(at.db)
            function settle(spring: Spring, to: real): void {
                if (graph.following || held || !graph.visible)
                    spring.jump(to)
                else
                    spring.target = to
            }
            onRestXChanged: settle(slideX, restX)
            onRestYChanged: settle(slideY, restY)
            Component.onCompleted: {
                slideX.jump(restX)
                slideY.jump(restY)
            }
            Spring { id: slideX; feel: Feels.glide }
            Spring { id: slideY; feel: Feels.glide }
            x: (held ? heldAt.x : slideX.value) - width / 2
            y: (held ? heldAt.y : slideY.value) - height / 2
            width: graph.markHit
            height: graph.markHit
            Rectangle {
                anchors.centerIn: parent
                width: graph.markSize
                height: width
                radius: width / 2
                color: mark.held || mark.index === graph.chosen ? Theme.accent : Theme.bg
                border.width: 1.5
                border.color: Theme.accent
            }
            MouseArea {
                id: hold
                anchors.fill: parent
                preventStealing: true
                property point grab
                property real startDb
                function follow(mouse: var): void {
                    const p = mapToItem(graph, mouse.x - grab.x, mouse.y - grab.y)
                    const x = Math.max(0, Math.min(graph.width, p.x))
                    const y = mark.at.vertical ? Math.max(0, Math.min(graph.height, p.y)) : graph.yOf(mark.at.db)
                    mark.heldAt = Qt.point(x, y)
                    graph.moved(mark.index, graph.freqAt(x), graph.dbAt(y) - graph.dbAt(graph.yOf(startDb)))
                }
                onPressed: mouse => {
                    grab = Qt.point(mouse.x - width / 2, mouse.y - height / 2)
                    startDb = mark.at.db
                    mark.heldAt = Qt.point(graph.xOf(mark.at.freq), graph.yOf(mark.at.db))
                    graph.picked(mark.index)
                }
                onPositionChanged: mouse => follow(mouse)
            }
        }
    }

    Repeater {
        model: graph.gridHz.length
        Txt {
            required property int index
            readonly property real freq: graph.gridHz[index]
            x: graph.xOf(freq) + 3
            y: graph.height - implicitHeight
            text: freq < 1000 ? freq : (freq / 1000) + "k"
            num: true
            font.pixelSize: Tokens.caption
            color: Theme.alpha(Theme.fg, Tokens.tertiaryAlpha)
        }
    }
}
