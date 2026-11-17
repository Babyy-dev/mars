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
    property var frozen: null
    property bool freezing: false
    property string before
    property string after
    default property alias scene: screen.data

    readonly property real fullZoom: Math.max(width / sceneWidth, height / sceneHeight)
    readonly property real framedZoom: Math.min(width / (framed.width + 2 * Tokens.previewFrameMargin), height / (framed.height + 2 * Tokens.previewFrameMargin))
    readonly property real zoom: framed.width > 0 && framed.height > 0 ? Math.max(fullZoom, framedZoom) : fullZoom
    readonly property real shiftX: Math.max(width - sceneWidth * zoom, Math.min(0, width / 2 - (framed.x + framed.width / 2) * zoom))
    readonly property real shiftY: Math.max(height - sceneHeight * zoom, Math.min(0, height / 2 - (framed.y + framed.height / 2) * zoom))
    readonly property bool mapped: visible && Window.window !== null && Window.window.visible

    function freeze(then: var): void {
        frozen = then
        freezing = true
        if (settled)
            capture()
    }
    function capture(): void {
        const then = frozen
        frozen = null
        freezing = false
        const ratio = Shell.devicePixelRatio(view)
        view.grabToImage(result => {
            saved.source = result.url
            divider.split = 0.5
            if (then)
                then()
        }, Qt.size(Math.ceil(view.width * ratio), Math.ceil(view.height * ratio)))
    }
    onSettledChanged: if (settled && freezing) capture()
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

    Rectangle {
        id: box
        anchors.fill: parent
        radius: Tokens.inner
        color: Theme.bg
        layer.enabled: true
        layer.effect: ShaderEffect {
            property size size: Qt.size(box.width, box.height)
            property real radius: Tokens.inner
            fragmentShader: "qrc:/shaders/round.frag.qsb"
        }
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
    Rectangle {
        anchors.fill: parent
        radius: Tokens.inner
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
