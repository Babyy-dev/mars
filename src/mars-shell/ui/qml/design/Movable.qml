pragma ComponentBehavior: Bound
import QtQuick

QtObject {
    id: movable

    required property Presence presence
    required property LayerSurface surface
    required property Item card
    property point pin: Qt.point(1, 0)
    property point anchorAt: Qt.point(0, 0)
    property bool resizable: false
    property real aspect: 1
    property size chrome: Qt.size(0, 0)
    property real minWidth: 0
    property real maxWidth: 0
    property real startWidth: 0
    property bool dragging: false
    property bool moved: false
    property bool pressed: false
    property point pressAt
    property point grabbed
    readonly property int movePx: 8
    readonly property real top: Tokens.barHeight + Tokens.gap
    signal resized(real contentWidth)
    signal resizeStarted()

    function placeAt(left: real, top: real, corner: point): void {
        moved = false
        pin = corner
        anchorAt = Qt.point(left + corner.x * presence.width, top + corner.y * presence.height)
        presence.x = Qt.binding(() => Math.round(movable.anchorAt.x - movable.pin.x * movable.presence.width))
        presence.y = Qt.binding(() => Math.round(movable.anchorAt.y - movable.pin.y * movable.presence.height))
        keepInside()
    }

    function repin(corner: point): void {
        anchorAt = Qt.point(presence.x + corner.x * presence.width, presence.y + corner.y * presence.height)
        pin = corner
    }

    function nearestCorner(): point {
        return Qt.point(presence.x + presence.width / 2 > surface.width / 2 ? 1 : 0,
                        presence.y + presence.height / 2 > surface.height / 2 ? 1 : 0)
    }

    function keepInside(): void {
        const w = presence.width, h = presence.height
        const left = Math.max(Tokens.gap, Math.min(anchorAt.x - pin.x * w, surface.width - w - Tokens.gap))
        const high = Math.max(top, Math.min(anchorAt.y - pin.y * h, surface.height - h - Tokens.gap))
        const next = Qt.point(left + pin.x * w, high + pin.y * h)
        if (next.x !== anchorAt.x || next.y !== anchorAt.y)
            anchorAt = next
    }

    function begin(sx: real, sy: real): void {
        pressed = true
        dragging = false
        pressAt = Qt.point(sx, sy)
    }

    function follow(sx: real, sy: real): void {
        if (!pressed)
            return
        const dx = sx - pressAt.x, dy = sy - pressAt.y
        if (!dragging) {
            if (dx * dx + dy * dy < movePx * movePx)
                return
            dragging = true
            grabbed = anchorAt
        }
        anchorAt = Qt.point(grabbed.x + dx, grabbed.y + dy)
        keepInside()
    }

    function end(): void {
        if (dragging) {
            moved = true
            repin(nearestCorner())
        }
        dragging = false
        pressed = false
    }

    function beginResize(corner: point, sx: real, sy: real): void {
        repin(Qt.point(1 - corner.x, 1 - corner.y))
        pressAt = Qt.point(sx, sy)
        startWidth = presence.width - chrome.width
        resizeStarted()
    }

    function followResize(corner: point, sx: real, sy: real): void {
        const across = (sx - pressAt.x) * (corner.x > 0 ? 1 : -1)
        const down = (sy - pressAt.y) * (corner.y > 0 ? 1 : -1) * aspect
        const grown = Math.abs(across) > Math.abs(down) ? across : down
        const roomy = Math.min(maxWidth, (surface.height - top - Tokens.gap - chrome.height) * aspect,
                               surface.width - 2 * Tokens.gap - chrome.width)
        resized(Math.round(Math.max(minWidth, Math.min(startWidth + grown, roomy))))
    }

    function endResize(): void {
        moved = true
        repin(nearestCorner())
        keepInside()
    }

    property Connections _sized: Connections {
        target: movable.presence
        function onWidthChanged() { movable.keepInside() }
        function onHeightChanged() { movable.keepInside() }
    }

    property MouseArea _area: MouseArea {
        parent: movable.card
        anchors.fill: parent
        z: -0.5
        preventStealing: true
        onPressed: mouse => {
            const p = mapToItem(null, mouse.x, mouse.y)
            movable.begin(p.x, p.y)
        }
        onPositionChanged: mouse => {
            const p = mapToItem(null, mouse.x, mouse.y)
            movable.follow(p.x, p.y)
        }
        onReleased: movable.end()
        onCanceled: movable.end()
    }

    property Item _grips: Item {
        parent: movable.card
        anchors.fill: parent
        z: 1
        Repeater {
            model: movable.resizable ? [Qt.point(0, 0), Qt.point(1, 0), Qt.point(0, 1), Qt.point(1, 1)] : []
            MouseArea {
                id: grip
                required property point modelData
                x: modelData.x * (movable.card.width - width)
                y: modelData.y * (movable.card.height - height)
                width: Tokens.resizeGrip
                height: Tokens.resizeGrip
                preventStealing: true
                cursorShape: modelData.x === modelData.y ? Qt.SizeFDiagCursor : Qt.SizeBDiagCursor
                onPressed: mouse => {
                    const p = mapToItem(null, mouse.x, mouse.y)
                    movable.beginResize(grip.modelData, p.x, p.y)
                }
                onPositionChanged: mouse => {
                    const p = mapToItem(null, mouse.x, mouse.y)
                    movable.followResize(grip.modelData, p.x, p.y)
                }
                onReleased: movable.endResize()
                onCanceled: movable.endResize()
            }
        }
    }
}
