pragma ComponentBehavior: Bound
import QtQuick

QtObject {
    id: carry

    property bool pressed: false
    property bool carrying: false
    property point pressAt
    property point grab
    property point at
    readonly property int movePx: 8
    readonly property int speedMs: 80
    readonly property real speedMost: 2400
    readonly property int kept: 8
    readonly property var times: new Array(kept).fill(0)
    readonly property var xs: new Array(kept).fill(0)
    readonly property var ys: new Array(kept).fill(0)
    property int newest: -1
    property int count: 0

    function press(pointer: point, topLeft: point): void {
        pressed = true
        carrying = false
        pressAt = pointer
        grab = Qt.point(pointer.x - topLeft.x, pointer.y - topLeft.y)
        at = topLeft
        count = 0
    }
    function move(pointer: point): bool {
        if (!pressed)
            return false
        const dx = pointer.x - pressAt.x, dy = pointer.y - pressAt.y
        if (!carrying && dx * dx + dy * dy < movePx * movePx)
            return false
        carrying = true
        at = Qt.point(pointer.x - grab.x, pointer.y - grab.y)
        newest = (newest + 1) % kept
        times[newest] = Clock.monotonic()
        xs[newest] = at.x
        ys[newest] = at.y
        count = Math.min(count + 1, kept)
        return true
    }
    function speed(): point {
        const window = speedMs / 1000
        if (count < 2 || Clock.monotonic() - times[newest] >= window)
            return Qt.point(0, 0)
        let oldest = newest
        for (let back = 1; back < count; ++back) {
            const i = (newest - back + kept) % kept
            if (times[newest] - times[i] >= window)
                break
            oldest = i
        }
        const span = Math.max(times[newest] - times[oldest], 1e-3)
        const capped = v => Math.max(-speedMost, Math.min(speedMost, v))
        return Qt.point(capped((xs[newest] - xs[oldest]) / span), capped((ys[newest] - ys[oldest]) / span))
    }
    function release(): void {
        pressed = false
        carrying = false
    }
}
