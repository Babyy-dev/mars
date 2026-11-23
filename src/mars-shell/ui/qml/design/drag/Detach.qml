pragma ComponentBehavior: Bound
import QtQuick

QtObject {
    id: detach

    property Presence presence: popover ? popover.presence : null
    property Popover popover: null
    readonly property int movePx: 8
    property bool floating: false
    property bool dragging: false
    property bool pressed: false
    property point pressAt
    property point grab
    property real bottomMargin: 0
    property point dockedTopLeft
    property real dockedX: 0
    property point dockedOrigin
    readonly property real dockedTop: Tokens.barHeight + Tokens.gap

    function begin(sx: real, sy: real): void {
        pressed = true
        dragging = false
        pressAt = Qt.point(sx, sy)
    }

    function update(sx: real, sy: real): void {
        if (!pressed)
            return
        const dx = sx - pressAt.x, dy = sy - pressAt.y
        if (!dragging) {
            if (dx * dx + dy * dy < movePx * movePx)
                return
            if (!floating && !float())
                return
            dragging = true
            grab = Qt.point(presence.x, bottomMargin)
        }
        const p = clamp(grab.x, grab.y, dx, dy)
        presence.shift = Qt.point(p.x - presence.x, bottomMargin - p.y)
        popover.setInputItems([presence.body])
    }

    function end(): void {
        const dropped = dragging && floating
        dragging = false
        pressed = false
        if (!dropped)
            return
        presence.x = Math.round(presence.x + presence.shift.x)
        bottomMargin = Math.round(bottomMargin - presence.shift.y)
        presence.shift = Qt.point(0, 0)
        popover.layer = LayerSurface.Top
        relayout()
    }

    function clamp(left: real, fromBottom: real, dx: real, dy: real): point {
        const w = presence.width, h = presence.height
        const x = Math.max(Tokens.gap, Math.min(left + dx, popover.width - w - Tokens.gap))
        const margin = Math.max(Tokens.gap, Math.min(fromBottom - dy, popover.height - h - Tokens.barHeight - Tokens.gap))
        return Qt.point(Math.round(x), Math.round(margin))
    }

    function float(): bool {
        if (!presence || !popover || !popover.window)
            return false
        dockedX = presence.x
        dockedOrigin = presence.origin
        dockedTopLeft = Qt.point(presence.x, presence.y)
        bottomMargin = Math.round(popover.height - presence.y - presence.height)
        presence.y = Qt.binding(() => detach.popover.height - detach.bottomMargin - detach.presence.height)
        popover.keyboard = LayerSurface.KeyboardOnDemand
        floating = true
        popover.floating = true
        relayout()
        return true
    }

    function dock(): void {
        if (!floating)
            return
        floating = false
        popover.floating = false
        dragging = false
        pressed = false
        presence.y = Qt.binding(() => detach.dockedTop)
        presence.x = dockedX
        presence.origin = dockedOrigin
        presence.shift = Qt.point(0, 0)
        presence.clearHome()
        popover.layer = LayerSurface.Overlay
        popover.keyboard = LayerSurface.KeyboardExclusive
        popover.setInputItems([])
    }

    function relayout(): void {
        if (!floating || dragging || presence.tripping)
            return
        if (presence.y < dockedTop)
            bottomMargin = Math.max(Tokens.gap, Math.round(bottomMargin - (dockedTop - presence.y)))
        popover.setInputItems([presence.body])
        presence.setHome(dockedTopLeft.x - presence.x, dockedTopLeft.y - presence.y)
    }

    property Connections _layout: Connections {
        target: detach.presence
        function onYChanged() { detach.relayout() }
        function onXChanged() { detach.relayout() }
        function onHeightChanged() { detach.relayout() }
        function onWidthChanged() { detach.relayout() }
    }
    property Connections _closed: Connections {
        target: detach.popover
        function onGone() { detach.dock() }
    }

    property MouseArea _area: MouseArea {
        parent: detach.presence ? detach.presence.body : null
        anchors.fill: parent
        z: -0.5
        preventStealing: true
        onPressed: mouse => {
            const p = mapToItem(null, mouse.x, mouse.y)
            detach.begin(p.x, p.y)
        }
        onPositionChanged: mouse => {
            const p = mapToItem(null, mouse.x, mouse.y)
            detach.update(p.x, p.y)
        }
        onReleased: detach.end()
        onCanceled: detach.end()
    }
}
