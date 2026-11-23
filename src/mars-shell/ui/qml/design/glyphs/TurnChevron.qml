pragma ComponentBehavior: Bound
import QtQuick

Glyph {
    id: chevron

    property bool open: false

    width: Tokens.chevronWidth
    text: Tokens.glyphNext
    color: Theme.alpha(Theme.fg, Tokens.tertiaryAlpha)
    font.pixelSize: Tokens.secondary
    renderType: Text.QtRendering
    rotation: 90 * turn.value

    Spring { id: turn; feel: Tokens.springy(Feels.fit); target: chevron.open ? 1 : 0 }
}
