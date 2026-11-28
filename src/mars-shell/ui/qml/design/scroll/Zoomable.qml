pragma ComponentBehavior: Bound
import QtQuick

Item {
    id: zoomable

    property size fitted
    property real zoom: 1
    property point pan: Qt.point(0, 0)
    property real gutter: 0
    property bool ownsWheel: false
    readonly property rect shownRect: Qt.rect(width / 2 + pan.x - fitted.width * zoom / 2,
                                              height / 2 + pan.y - fitted.height * zoom / 2,
                                              fitted.width * zoom, fitted.height * zoom)
    default property alias content: picture.data

    readonly property real wheelNotch: 120
    readonly property real touchpadPxPerStep: 20

    clip: true

    function fit(): void {
        zoom = 1
        pan = Qt.point(0, 0)
    }
    function zoomAt(wanted: real, x: real, y: real): void {
        const next = Math.max(1, Math.min(Tokens.viewerDeepest, wanted))
        const ratio = next / zoom
        const fromMiddleX = x - width / 2
        const fromMiddleY = y - height / 2
        zoom = next
        moveTo(fromMiddleX - (fromMiddleX - pan.x) * ratio, fromMiddleY - (fromMiddleY - pan.y) * ratio)
    }
    function zoomBy(steps: real): void {
        zoomAt(zoom * Math.pow(Tokens.viewerZoomStep, steps), width / 2, height / 2)
    }
    function moveTo(x: real, y: real): void {
        pan = Qt.point(keptInside(x, fitted.width, width), keptInside(y, fitted.height, height))
    }
    function keptInside(along: real, own: real, room: real): real {
        const spare = (own * zoom - room) / 2
        return spare <= 0 ? 0 : Math.max(-spare, Math.min(spare, along))
    }
    function zoomedByKey(event: KeyEvent): bool {
        if (event.key === Qt.Key_Plus || event.key === Qt.Key_Equal)
            zoomBy(1)
        else if (event.key === Qt.Key_Minus)
            zoomBy(-1)
        else if (event.key === Qt.Key_0)
            fit()
        else
            return false
        return true
    }
    function wheeled(pixels: point, angle: point, zooms: bool, at: point): bool {
        if (zooms) {
            const steps = pixels.y !== 0 ? pixels.y / touchpadPxPerStep : angle.y / wheelNotch
            zoomAt(zoom * Math.pow(Tokens.viewerZoomStep, steps), at.x, at.y)
            return true
        }
        if (zoom <= 1)
            return false
        moveTo(pan.x + pixels.x, pan.y + pixels.y)
        return true
    }
    function scrolled(pixels: point, angle: point, phased: bool, at: point): void {
        if (!phased)
            zoomAt(zoom * Math.pow(Tokens.viewerZoomStep, angle.y / wheelNotch), at.x, at.y)
        else if (zoom > 1)
            moveTo(pan.x + pixels.x, pan.y + pixels.y)
        else if (pixels.y !== 0)
            zoomAt(zoom * Math.pow(Tokens.viewerZoomStep, pixels.y / touchpadPxPerStep), at.x, at.y)
    }

    onWidthChanged: moveTo(pan.x, pan.y)
    onHeightChanged: moveTo(pan.x, pan.y)

    Item {
        id: picture
        x: zoomable.gutter
        width: zoomable.width - 2 * zoomable.gutter
        height: zoomable.height
        transform: [
            Scale {
                origin.x: picture.width / 2
                origin.y: zoomable.height / 2
                xScale: zoomable.zoom
                yScale: zoomable.zoom
            },
            Translate { x: zoomable.pan.x; y: zoomable.pan.y }
        ]
    }
    WheelHandler {
        id: wheelInput
        target: null
        enabled: zoomable.ownsWheel
        acceptedDevices: PointerDevice.Mouse | PointerDevice.TouchPad
        onWheel: event => event.accepted = zoomable.wheeled(event.pixelDelta, event.angleDelta,
                                                            event.modifiers & Qt.ControlModifier, wheelInput.point.position)
    }
    PinchHandler {
        target: null
        property real pinchedFrom: 1
        onActiveChanged: if (active) pinchedFrom = zoomable.zoom
        onActiveScaleChanged: if (active) zoomable.zoomAt(pinchedFrom * activeScale, centroid.position.x, centroid.position.y)
    }
    DragHandler {
        target: null
        enabled: zoomable.zoom > 1
        property point from
        onActiveChanged: if (active) from = zoomable.pan
        onTranslationChanged: if (active) zoomable.moveTo(from.x + translation.x, from.y + translation.y)
    }
    TapHandler {
        onDoubleTapped: eventPoint => {
            const at = eventPoint.position
            zoomable.zoomAt(zoomable.zoom > 1 ? 1 : Tokens.viewerOneToOne, at.x, at.y)
        }
    }
}
