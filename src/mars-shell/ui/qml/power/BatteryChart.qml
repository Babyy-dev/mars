pragma ComponentBehavior: Bound
import QtQuick

Item {
    id: chart
    property var history: []
    property real hours: 24
    property real gapAfter: 360
    property real capacity: -1
    property bool charging: false
    property real limit: 100

    onHistoryChanged: canvas.requestPaint()
    onCapacityChanged: canvas.requestPaint()
    onChargingChanged: canvas.requestPaint()
    onLimitChanged: canvas.requestPaint()
    Connections {
        target: Theme
        function onChanged() { canvas.requestPaint() }
    }

    Canvas {
        id: canvas
        width: chart.width
        height: chart.height
        renderTarget: Canvas.Image
        antialiasing: true
        onWidthChanged: requestPaint()

        onPaint: {
            const ctx = getContext("2d")
            const W = chart.width, H = chart.height
            ctx.reset()
            const now = Date.now() / 1000
            const t0 = now - chart.hours * 3600
            const pts = chart.history.map(s => [s.t, s.c, s.chg ? 1 : 0])
            if (chart.capacity >= 0)
                pts.push([now, chart.capacity, chart.charging ? 1 : 0])
            const xy = (t, c) => [(t - t0) / (now - t0) * W, H - 1 - (H - 2) * c / 100]
            const fg = Theme.fg, green = Theme.green
            const rgba = (c, a) => Qt.rgba(c.r, c.g, c.b, a)

            ctx.lineWidth = 1
            ctx.setLineDash([2, 3])
            const guides = [[50, Tokens.divider]]
            if (chart.limit < 100)
                guides.push([chart.limit, 0.25])
            for (const [level, alpha] of guides) {
                const y = Math.round(xy(now, level)[1]) + 0.5
                ctx.strokeStyle = rgba(fg, alpha)
                ctx.beginPath()
                ctx.moveTo(0, y)
                ctx.lineTo(W, y)
                ctx.stroke()
            }
            ctx.setLineDash([])

            const runs = []
            let run = []
            for (const p of pts) {
                if (run.length && p[0] - run[run.length - 1][0] > chart.gapAfter) {
                    runs.push(run)
                    run = []
                }
                run.push(p)
            }
            runs.push(run)

            ctx.lineWidth = 1.5
            ctx.lineJoin = "round"
            for (const r of runs) {
                if (r.length < 2)
                    continue
                const c = r.map(p => xy(p[0], p[1]))
                ctx.beginPath()
                ctx.moveTo(c[0][0], H)
                for (const [x, y] of c)
                    ctx.lineTo(x, y)
                ctx.lineTo(c[c.length - 1][0], H)
                ctx.closePath()
                ctx.fillStyle = rgba(fg, 0.08)
                ctx.fill()
                for (let i = 1; i < c.length; ++i) {
                    ctx.strokeStyle = r[i][2] ? rgba(green, 1) : rgba(fg, 0.9)
                    ctx.beginPath()
                    ctx.moveTo(c[i - 1][0], c[i - 1][1])
                    ctx.lineTo(c[i][0], c[i][1])
                    ctx.stroke()
                }
            }
        }
    }
}
