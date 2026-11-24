pragma ComponentBehavior: Bound
import QtQuick

GlyphButton {
    id: button

    property bool copied: false
    signal copy()

    glyph: copied ? Tokens.glyphCheck : Tokens.glyphCopy
    tip: copied ? "Copied" : "Copy"
    onClicked: {
        copy()
        copied = true
        reset.restart()
        pop()
    }

    Timer {
        id: reset
        interval: Tokens.copiedMs
        onTriggered: button.copied = false
    }
}
