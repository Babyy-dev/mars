pragma ComponentBehavior: Bound
import QtQuick

Item {
    id: pointer

    required property point at
    property bool shown: false
    property bool pressed: false
    property bool cross: false

    readonly property real tipX: px.value
    readonly property real tipY: py.value
    readonly property real ringSize: 14
    readonly property real crossArm: 7
    readonly property real arrowSize: 13
    readonly property real outline: 1

    onShownChanged: {
        if (shown && fade.value < Tokens.hover)
            Qt.callLater(() => {
                px.jump(pointer.at.x)
                py.jump(pointer.at.y)
            })
    }

    x: px.value
    y: py.value
    opacity: Math.max(0, fade.value)
    visible: opacity > 0.01

    Spring { id: px; feel: Feels.glide; target: pointer.at.x }
    Spring { id: py; feel: Feels.glide; target: pointer.at.y }
    Spring { id: fade; feel: Feels.fade; target: pointer.shown ? 1 : 0 }
    Spring { id: ring; feel: Tokens.springy(Feels.pop); target: pointer.pressed ? 1 : 0 }

    RoundedBox {
        x: -width / 2
        y: -height / 2
        width: pointer.ringSize
        height: pointer.ringSize
        radius: width / 2
        color: Theme.alpha(Theme.accent, Tokens.tertiaryAlpha)
        scale: Math.max(0, ring.value)
        opacity: Tokens.unit(ring.value)
    }
    Glyph {
        visible: !pointer.cross
        text: Tokens.glyphPointer
        font.pixelSize: pointer.arrowSize
        color: Theme.fgBright
        style: Text.Outline
        styleColor: Theme.bg
        x: -pointer.outline * 3
        y: -pointer.outline * 2
    }
    Item {
        visible: pointer.cross
        Rectangle { x: -pointer.crossArm; y: -pointer.outline / 2; width: 2 * pointer.crossArm; height: pointer.outline; color: Theme.fgBright }
        Rectangle { x: -pointer.outline / 2; y: -pointer.crossArm; width: pointer.outline; height: 2 * pointer.crossArm; color: Theme.fgBright }
    }
}
