pragma ComponentBehavior: Bound
import QtQuick

LayerSurface {
    id: frost

    readonly property int fallbackMs: 100
    property var _then: null

    name: "frost"
    layer: LayerSurface.Overlay
    anchors: LayerSurface.AnchorTop | LayerSurface.AnchorBottom | LayerSurface.AnchorLeft | LayerSurface.AnchorRight
    exclusiveZone: -1
    keyboard: LayerSurface.KeyboardNone
    inputTransparent: true

    function show(then: var): void {
        if (shown && !_then) {
            if (then) then()
            return
        }
        _then = then ?? null
        shown = true
        fallback.restart()
    }
    function hide(): void {
        _then = null
        fallback.stop()
        shown = false
    }
    function _over(): void {
        fallback.stop()
        const t = _then
        _then = null
        if (t) t()
    }

    onFirstFrame: _over()
    property Timer fallback: Timer { interval: frost.fallbackMs; onTriggered: frost._over() }

    Rectangle {
        width: frost.width
        height: frost.height
        color: Qt.rgba(0, 0, 0, Tokens.scrimAlpha)
        BlurArea { anchors.fill: parent }
    }
}
