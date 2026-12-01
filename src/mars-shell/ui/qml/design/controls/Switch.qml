pragma ComponentBehavior: Bound
import QtQuick

Item {
    id: sw

    property bool checked: false
    property bool holdFlip: false
    property var act: null
    signal toggled(bool on)

    implicitWidth: 2 * (Tokens.switchKnob + 2 * knobInset)
    implicitHeight: Tokens.switchKnob + 2 * knobInset
    Accessible.role: Accessible.CheckBox
    Accessible.checkable: true
    Accessible.checked: sw.checked
    Accessible.onToggleAction: sw.flip(!sw.checked)
    Accessible.onPressAction: sw.flip(!sw.checked)
    opacity: enabled ? 1 : 0.5
    layer.enabled: !enabled
    PixelSnap.active: layer.enabled

    readonly property real knobInset: 2
    readonly property real dragFromPx: 4
    readonly property real travel: width - Tokens.switchKnob - 2 * knobInset
    readonly property real pos: slide.value
    readonly property real squish: press.value * Tokens.switchSquish
    property bool dragging: false
    readonly property bool lit: slide.target >= 0.5
    property bool awaiting: false
    property int flipId: 0
    onCheckedChanged: {
        awaiting = false
        if (!dragging)
            slide.target = checked ? 1 : 0
    }
    Component.onCompleted: slide.jump(checked ? 1 : 0)

    function snapBack(): void {
        awaiting = false
        if (!dragging)
            slide.target = checked ? 1 : 0
    }
    function flip(on: bool): void {
        slide.target = on ? 1 : 0
        if (on === checked)
            return
        toggled(on)
        if (!act || holdFlip)
            return
        awaiting = true
        const mine = ++flipId
        act(on, (ok, reply) => {
            if (!ok && mine === sw.flipId && sw.awaiting)
                sw.snapBack()
        })
    }

    Spring { id: slide; feel: Tokens.springy(Feels.snap) }
    Spring { id: press; feel: Feels.press }

    RoundedBox {
        anchors.fill: parent
        radius: height / 2
        color: sw.lit ? Theme.accent : Theme.alpha(Theme.fg, Tokens.switchOffAlpha)
        Behavior on color { ColorAnimation { duration: Tokens.switchColorMs; easing.type: Easing.OutQuad } }
    }

    Item {
        id: knob
        x: sw.knobInset + sw.pos * (sw.travel - sw.squish)
        y: sw.knobInset
        width: Tokens.switchKnob + sw.squish
        height: width
        Shadow {
            card: knob
            radius: height / 2
            layers: [[1, 2, 0.35], [0, 0, 0]]
            room: [3, 2, 4]
        }
        RoundedBox {
            anchors.fill: parent
            radius: height / 2
            color: "white"
        }
    }

    MouseArea {
        anchors.fill: parent
        preventStealing: true
        cursorShape: Qt.PointingHandCursor
        property real startX: 0
        property real startPos: 0
        property bool moved: false
        onPressedChanged: press.target = pressed ? 1 : 0
        onPressed: mouse => {
            startX = mouse.x
            startPos = sw.pos
            moved = false
        }
        onPositionChanged: mouse => {
            if (!moved && Math.abs(mouse.x - startX) < sw.dragFromPx)
                return
            moved = true
            sw.dragging = true
            slide.jump(Math.max(0, Math.min(1, startPos + (mouse.x - startX) / sw.travel)))
        }
        onReleased: {
            if (moved) {
                sw.dragging = false
                sw.flip(sw.pos >= 0.5)
            } else {
                sw.flip(!sw.lit)
            }
        }
        onCanceled: {
            sw.dragging = false
            sw.snapBack()
        }
    }
}
