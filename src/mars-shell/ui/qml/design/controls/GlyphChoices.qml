pragma ComponentBehavior: Bound
import QtQuick

Flow {
    id: glyphs

    property var choices: []
    property var chosen: null
    property var act: null
    signal picked(var key)

    spacing: Tokens.controlGap
    opacity: enabled ? 1 : Tokens.disabledAlpha

    HeldPick { id: hold; inEffect: glyphs.chosen }

    Repeater {
        model: glyphs.choices
        Swatch {
            required property var modelData
            glyph: modelData.glyph
            tip: modelData.name
            chosen: modelData.key === hold.shown
            busy: hold.holds(modelData.key)
            onPicked: {
                glyphs.picked(modelData.key)
                hold.choose(modelData.key, glyphs.act)
            }
        }
    }
}
