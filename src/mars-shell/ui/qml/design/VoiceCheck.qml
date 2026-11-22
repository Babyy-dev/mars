pragma ComponentBehavior: Bound
import QtQuick

Canvas {
    id: check

    required property real progress
    property color ink: Theme.fg
    readonly property real lineWidth: 2.4
    readonly property real fadeInSpeed: 3

    visible: progress > 0.01
    onProgressChanged: requestPaint()
    onInkChanged: requestPaint()
    onPaint: {
        const ctx = getContext("2d")
        ctx.reset()
        const cx = width / 2, cy = height / 2
        const p = [[cx - 6.5, cy + 0.5], [cx - 2, cy + 5], [cx + 7, cy - 5]]
        const ls = [Math.hypot(p[1][0] - p[0][0], p[1][1] - p[0][1]), Math.hypot(p[2][0] - p[1][0], p[2][1] - p[1][1])]
        let left = Tokens.unit(progress) * (ls[0] + ls[1])
        ctx.strokeStyle = Theme.alpha(check.ink, Math.min(1, progress * fadeInSpeed))
        ctx.lineWidth = lineWidth
        ctx.lineCap = "round"
        ctx.lineJoin = "round"
        ctx.beginPath()
        ctx.moveTo(p[0][0], p[0][1])
        for (let i = 0; i < 2 && left > 0; ++i) {
            const f = Math.min(1, left / ls[i])
            ctx.lineTo(p[i][0] + (p[i + 1][0] - p[i][0]) * f, p[i][1] + (p[i + 1][1] - p[i][1]) * f)
            left -= ls[i]
        }
        ctx.stroke()
    }
}
