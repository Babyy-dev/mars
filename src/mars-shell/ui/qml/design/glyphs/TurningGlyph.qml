pragma ComponentBehavior: Bound
import QtQuick

Glyph {
    id: glyph

    property bool turning: false
    property bool moving: false
    readonly property bool mapped: OnScreen.shown

    renderType: moving ? Text.QtRendering : Text.NativeRendering

    RotationAnimator on rotation {
        from: 0
        to: 360
        duration: Tokens.spinMs
        loops: Animation.Infinite
        alwaysRunToEnd: true
        running: glyph.turning && glyph.mapped
        onStarted: glyph.moving = true
        onStopped: glyph.moving = false
    }
}
