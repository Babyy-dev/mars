pragma ComponentBehavior: Bound
import QtQuick

Rectangle {
    id: caret
    property rect rect
    property bool on: false
    x: Math.round(rect.x)
    y: rect.y
    width: 1
    height: rect.height
    color: Theme.accent
    visible: on && lit

    property bool lit: true
    property real idleSince: 0

    function restart(): void {
        lit = true
        idleSince = Date.now()
        blink.restart()
    }
    onOnChanged: if (on) restart()
    onRectChanged: restart()

    Timer {
        id: blink
        running: caret.on
        repeat: true
        interval: caret.lit ? Tokens.caretBlinkMs * 2 / 3 : Tokens.caretBlinkMs / 3
        onTriggered: {
            if (caret.lit && Date.now() - caret.idleSince >= Tokens.caretBlinkTimeoutMs) {
                stop()
                return
            }
            caret.lit = !caret.lit
        }
    }
}
