pragma ComponentBehavior: Bound
import QtQuick

Canvas {
    id: hatch

    property color ink: Theme.alpha(Theme.fg, inkAlpha)
    property color ground: Theme.alpha(Theme.fg, groundAlpha)
    property real leftRadius: 0
    property real rightRadius: 0

    readonly property real inkAlpha: 0.26
    readonly property real groundAlpha: 0.12
    readonly property real stripe: 2
    readonly property real period: 6

    onInkChanged: requestPaint()
    onGroundChanged: requestPaint()
    onWidthChanged: requestPaint()
    onHeightChanged: requestPaint()
    onLeftRadiusChanged: requestPaint()
    onRightRadiusChanged: requestPaint()

    function outline(paint: var): void {
        const left = Math.min(leftRadius, height / 2)
        const right = Math.min(rightRadius, height / 2)
        paint.beginPath()
        paint.moveTo(left, 0)
        paint.arcTo(width, 0, width, height, right)
        paint.arcTo(width, height, 0, height, right)
        paint.arcTo(0, height, 0, 0, left)
        paint.arcTo(0, 0, width, 0, left)
        paint.closePath()
    }

    onPaint: {
        const paint = getContext("2d")
        paint.reset()
        outline(paint)
        paint.clip()
        paint.fillStyle = ground
        paint.fillRect(0, 0, width, height)
        paint.strokeStyle = ink
        paint.lineWidth = stripe
        for (let at = -height; at < width + height; at += period) {
            paint.beginPath()
            paint.moveTo(at, height)
            paint.lineTo(at + height, 0)
            paint.stroke()
        }
    }
}
