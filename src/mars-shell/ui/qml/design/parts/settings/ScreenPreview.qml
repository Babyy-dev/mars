pragma ComponentBehavior: Bound
import QtQuick

Item {
    id: preview

    required property real sceneWidth
    required property real sceneHeight
    required property rect framed
    property string caption
    property bool comparing: false
    property bool settled: true
    property var waiting: []
    property bool grabbing: false
    property string before
    property string after
    default property alias scene: screen.data

    readonly property real fullZoom: Math.max(width / sceneWidth, height / sceneHeight)
    readonly property real framedZoom: Math.min(width / (framed.width + 2 * Tokens.previewFrameMargin), height / (framed.height + 2 * Tokens.previewFrameMargin))
    readonly property real zoom: framed.width > 0 && framed.height > 0 ? Math.max(fullZoom, framedZoom) : fullZoom
    readonly property real shiftX: Math.max(width - sceneWidth * zoom, Math.min(0, width / 2 - (framed.x + framed.width / 2) * zoom))
    readonly property real shiftY: Math.max(height - sceneHeight * zoom, Math.min(0, height / 2 - (framed.y + framed.height / 2) * zoom))
    readonly property bool windowShown: Window.window !== null && Window.window.visible
    readonly property bool mapped: visible && windowShown

    function freeze(then: var): void {
        waiting = waiting.concat([then])
        if (settled && !grabbing)
            capture()
    }
    function capture(): void {
        grabbing = true
        const ratio = Shell.devicePixelRatio(view)
        const started = view.grabToImage(result => preview.grabbed(result.url), Qt.size(Math.ceil(view.width * ratio), Math.ceil(view.height * ratio)))
        if (!started)
            release("")
    }
    function grabbed(picture: url): void {
        if (grabbing)
            release(picture)
    }
    function release(picture: url): void {
        saved.source = picture
        divider.split = 0.5
        const frozen = waiting
        waiting = []
        grabbing = false
        for (const then of frozen)
            then()
    }
    onWindowShownChanged: if (!windowShown && grabbing) release("")
    onSettledChanged: if (settled && waiting.length > 0 && !grabbing) capture()
    onComparingChanged: if (!comparing) saved.source = ""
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
    onShiftXChanged: frame()
    onShiftYChanged: frame()
    onMappedChanged: frame()
    Component.onCompleted: frame()

    Spring { id: zoomSpring; feel: Feels.glide }
    Spring { id: panX; feel: Feels.glide }
    Spring { id: panY; feel: Feels.glide }

    RoundedLayer {
        id: box
        anchors.fill: parent
        Item {
            id: view
            anchors.fill: parent
            Item {
                id: screen
                enabled: false
                width: preview.sceneWidth
                height: preview.sceneHeight
                layer.enabled: true
                layer.mipmap: true
                layer.smooth: true
                layer.textureSize: Qt.size(preview.sceneWidth, preview.sceneHeight)
                transform: [
                    Scale { xScale: zoomSpring.value; yScale: zoomSpring.value },
                    Translate { x: panX.value; y: panY.value }
                ]
            }
        }
        Item {
            visible: preview.comparing
            width: divider.splitX
            height: box.height
            clip: true
            Image {
                id: saved
                width: box.width
                height: box.height
                cache: false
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
