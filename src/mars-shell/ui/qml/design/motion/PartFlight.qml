pragma ComponentBehavior: Bound
import QtQuick

Item {
    id: partFlight

    required property real at
    required property real fromShown
    required property Item sourceFrame
    required property Item pageFrame
    property Item from
    property Item to
    property bool paired: false
    property rect fromRect
    property rect toRect
    property real fromSize: 1
    property real growth: 1
    readonly property point pin: (to as Text) ? Qt.point(0, 0) : Qt.point(0.5, 0.5)

    readonly property real toArrivesAt: 0.1
    readonly property real drawnScale: 1 + (growth - 1) * at
    readonly property point fromPin: Qt.point(fromRect.x + pin.x * fromRect.width, fromRect.y + pin.y * fromRect.height)
    readonly property point toPin: Qt.point(toRect.x + pin.x * toRect.width, toRect.y + pin.y * toRect.height)
    readonly property point pinNow: Qt.point(fromPin.x + (toPin.x - fromPin.x) * at, fromPin.y + (toPin.y - fromPin.y) * at)

    function shows(part: Item): bool {
        return part !== null && part.visible && part.width > 0 && part.height > 0
    }

    function typeSize(part: Item, drawn: rect): real {
        const text = part as Text
        return text ? text.font.pixelSize * drawn.height / part.height : drawn.height
    }

    function measure(): void {
        const fromKnown = from !== null ? shows(from) : paired
        paired = fromKnown && shows(to)
        if (paired)
            follow()
    }

    function follow(): void {
        if (from !== null && shows(from)) {
            fromRect = sourceFrame.mapFromItem(from, 0, 0, from.width, from.height)
            fromSize = typeSize(from, fromRect)
        }
        if (!shows(to))
            return
        toRect = pageFrame.mapFromItem(to, 0, 0, to.width, to.height)
        growth = typeSize(to, toRect) / fromSize
    }

    onAtChanged: if (visible) follow()

    ShaderEffectSource {
        id: toPicture
        x: partFlight.pinNow.x - partFlight.pin.x * width * scale
        y: partFlight.pinNow.y - partFlight.pin.y * height * scale
        width: partFlight.toRect.width
        height: partFlight.toRect.height
        transformOrigin: Item.TopLeft
        scale: partFlight.drawnScale / partFlight.growth
        opacity: Tokens.unit(partFlight.at / partFlight.toArrivesAt)
        sourceItem: partFlight.to
        hideSource: partFlight.visible
        mipmap: true
    }

    ShaderEffectSource {
        id: fromPicture
        x: partFlight.pinNow.x - partFlight.pin.x * width * scale
        y: partFlight.pinNow.y - partFlight.pin.y * height * scale
        width: partFlight.fromRect.width
        height: partFlight.fromRect.height
        transformOrigin: Item.TopLeft
        scale: partFlight.drawnScale
        opacity: partFlight.fromShown
        sourceItem: partFlight.from
        hideSource: partFlight.visible
        mipmap: true
    }
}
