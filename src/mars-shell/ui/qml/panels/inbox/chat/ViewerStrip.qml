pragma ComponentBehavior: Bound
import QtQuick

ListView {
    id: strip

    property var items: []
    property int at: -1
    property real towardNext: 0
    property bool placed: false
    signal picked(int index)

    readonly property real pitch: Tokens.viewerStripThumb + spacing

    function look(by: real): void {
        middle.target = Math.max(0, Math.min(count - 1, middle.target + by))
    }
    function wheeled(pixels: point, angle: point): void {
        if (pixels.x !== 0 || pixels.y !== 0)
            look(-(pixels.x + pixels.y) / pitch)
        else
            look(-(angle.x + angle.y) / Tokens.wheelNotch * Tokens.viewerStripPerNotch)
    }
    function place(): void {
        contentX = originX - leftMargin + middle.value * pitch
    }

    visible: items.length > 1
    orientation: ListView.Horizontal
    interactive: false
    height: Tokens.viewerStripThumb + 2 * Tokens.pad
    spacing: Tokens.viewerStripGap
    model: items
    leftMargin: (width - Tokens.viewerStripThumb) / 2
    rightMargin: leftMargin

    onAtChanged: {
        if (at < 0) {
            placed = false
        } else if (placed) {
            middle.target = at
        } else {
            placed = true
            middle.jump(at)
        }
    }
    onTowardNextChanged: if (at >= 0) middle.jump(at + towardNext)
    onWidthChanged: place()
    onOriginXChanged: place()

    Spring {
        id: middle
        feel: Feels.glide
        onValueChanged: strip.place()
    }

    WheelHandler {
        target: null
        orientation: Qt.Horizontal | Qt.Vertical
        acceptedDevices: PointerDevice.Mouse | PointerDevice.TouchPad
        onWheel: event => strip.wheeled(event.pixelDelta, event.angleDelta)
    }

    delegate: Item {
        id: cell
        required property var modelData
        required property int index
        width: Tokens.viewerStripThumb
        height: strip.height
        opacity: index === strip.at ? 1 : hover.hovered ? Tokens.viewerStripHovered : Tokens.viewerStripAside
        Item {
            y: Tokens.pad
            width: Tokens.viewerStripThumb
            height: Tokens.viewerStripThumb
            Rectangle {
                anchors.fill: parent
                radius: Tokens.small
                color: Qt.rgba(1, 1, 1, Tokens.viewerStripBlank)
            }
            RoundImage {
                id: thumbImage
                anchors.fill: parent
                radius: Tokens.small
                readonly property string picture: cell.modelData.thumb || cell.modelData.poster
                                                  || (cell.modelData.kind === "image" ? cell.modelData.media ?? "" : "")
                source: picture !== "" ? "file://" + picture : ""
            }
            FocusRing {
                visible: cell.index === strip.at
                around: thumbImage
                cornerRadius: Tokens.small
            }
            HoverHandler { id: hover; cursorShape: Qt.PointingHandCursor }
            TapHandler {
                gesturePolicy: TapHandler.ReleaseWithinBounds
                onTapped: strip.picked(cell.index)
            }
        }
    }
}
