pragma ComponentBehavior: Bound
import QtQuick

Canvas {
    id: qr

    property var rows: []
    property int target: 160
    property int times: 1
    property color color: Theme.bg
    readonly property real dot: 0.86
    readonly property real dotRound: 0.32
    readonly property int eye: 7
    readonly property real eyeOuterRound: 2.2
    readonly property real eyeRingRound: 1.4
    readonly property real eyePupilRound: 1.0
    readonly property int eyePupil: 3
    readonly property int n: rows ? rows.length : 0
    readonly property int cell: n ? Math.max(1, Math.floor(target / n)) * times : 0

    implicitWidth: cell * n
    implicitHeight: cell * n
    renderStrategy: Canvas.Cooperative
    onRowsChanged: requestPaint()
    onColorChanged: requestPaint()
    onCellChanged: requestPaint()
    onVisibleChanged: if (visible) requestPaint()

    function dark(r: int, c: int): bool {
        const row = rows[r]
        if (typeof row === "string")
            return row[c] === "#" || row[c] === "1"
        return !!row[c]
    }
    function roundRect(ctx: var, x: real, y: real, s: real, radius: real): void {
        ctx.moveTo(x + radius, y)
        ctx.arcTo(x + s, y, x + s, y + s, radius)
        ctx.arcTo(x + s, y + s, x, y + s, radius)
        ctx.arcTo(x, y + s, x, y, radius)
        ctx.arcTo(x, y, x + s, y, radius)
        ctx.closePath()
    }

    onPaint: {
        const ctx = getContext("2d")
        ctx.reset()
        if (!n)
            return
        const m = cell
        ctx.fillStyle = color
        const eyes = [[0, 0], [n - eye, 0], [0, n - eye]]
        for (const [ex, ey] of eyes) {
            const x = ex * m, y = ey * m
            ctx.beginPath()
            roundRect(ctx, x, y, eye * m, eyeOuterRound * m)
            roundRect(ctx, x + m, y + m, (eye - 2) * m, eyeRingRound * m)
            ctx.fillRule = Qt.OddEvenFill
            ctx.fill()
            ctx.fillRule = Qt.WindingFill
            ctx.beginPath()
            roundRect(ctx, x + 2 * m, y + 2 * m, eyePupil * m, eyePupilRound * m)
            ctx.fill()
        }
        const d = dot * m, inset = (m - d) / 2
        ctx.beginPath()
        for (let r = 0; r < n; ++r)
            for (let c = 0; c < n; ++c) {
                if (!dark(r, c))
                    continue
                if (eyes.some(([ex, ey]) => ex <= c && c < ex + eye && ey <= r && r < ey + eye))
                    continue
                roundRect(ctx, c * m + inset, r * m + inset, d, dotRound * d)
            }
        ctx.fill()
    }
}
