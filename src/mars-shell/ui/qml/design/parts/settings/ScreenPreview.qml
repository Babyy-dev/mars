pragma ComponentBehavior: Bound
import QtQuick

Item {
    id: preview

    required property real sceneWidth
    required property real sceneHeight
    required property rect framed
    property string caption
    property bool comparing: false
    property string before
    property string after
    default property alias scene: screen.data
    property alias savedScene: savedScreen.data

    readonly property real fullZoom: Math.max(width / sceneWidth, height / sceneHeight)
    readonly property real zoom: zoomFor(framed)
    readonly property real ratio: Shell.devicePixelRatio(preview)
    readonly property real neededSharpness: Math.max(1, zoom * ratio)
    property real sharpness: neededSharpness
    readonly property real shiftX: Math.max(width - sceneWidth * zoom, Math.min(0, width / 2 - (framed.x + framed.width / 2) * zoom))
    readonly property real shiftY: Math.max(height - sceneHeight * zoom, Math.min(0, height / 2 - (framed.y + framed.height / 2) * zoom))
    readonly property bool mapped: visible && Window.window !== null && Window.window.visible

    function zoomFor(frame: rect): real {
        if (frame.width <= 0 || frame.height <= 0)
            return fullZoom
        return Math.max(fullZoom, Math.min(width / (frame.width + 2 * Tokens.previewFrameMargin), height / (frame.height + 2 * Tokens.previewFrameMargin)))
    }
    function sharpen(): void {
        sharpness = zoomSpring.running ? Math.max(sharpness, neededSharpness) : neededSharpness
    }
    function frame(): void {
        if (!mapped || width <= 0) {
            zoomSpring.jump(zoom)
            panX.jump(shiftX)
            panY.jump(shiftY)
            return
        }
        zoomSpring.target = zoom
        panX.target = shiftX
        panY.target = shiftY
    }
    onZoomChanged: frame()
    onNeededSharpnessChanged: sharpen()
    onShiftXChanged: frame()
    onShiftYChanged: frame()
    onMappedChanged: frame()
    onComparingChanged: if (comparing) divider.split = 0.5
    Component.onCompleted: frame()

    Spring { id: zoomSpring; feel: Feels.glide; onRunningChanged: preview.sharpen() }
    Spring { id: panX; feel: Feels.glide }
    Spring { id: panY; feel: Feels.glide }
    Scale { id: zoomed; xScale: zoomSpring.value; yScale: zoomSpring.value }
    Translate { id: panned; x: panX.value; y: panY.value }

    RoundedLayer {
        id: box
        anchors.fill: parent
        PreviewStage {
            id: screen
            width: preview.sceneWidth
            height: preview.sceneHeight
            enabled: false
            sharpness: preview.sharpness
            transform: [zoomed, panned]
        }
        Item {
            visible: preview.comparing
            width: divider.splitX
            height: box.height
            clip: true
            PreviewStage {
                id: savedScreen
                width: preview.sceneWidth
                height: preview.sceneHeight
                enabled: false
                sharpness: preview.sharpness
                transform: [zoomed, panned]
            }
        }
        CompareDivider {
            id: divider
            anchors.fill: parent
            visible: preview.comparing
            before: preview.before
            after: preview.after
        }
    }
    RoundedBox {
        anchors.fill: parent
        Concentric.minimum: Tokens.control
        color: "transparent"
        border.width: 1
        border.color: Theme.alpha(Theme.fg, Tokens.divider)
    }
    PictureLabel {
        x: Tokens.pictureLabelInset
        y: preview.height - height - Tokens.pictureLabelInset
        visible: !preview.comparing && text !== ""
        text: preview.caption
    }
}
