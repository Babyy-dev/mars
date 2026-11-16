pragma ComponentBehavior: Bound
import QtQuick

Item {
    id: slot
    property string glyph
    property string tip
    property bool danger: false
    property bool turned: false
    property bool shown: true
    signal clicked()
    width: Tokens.iconButton - Tokens.disclosureOverhang
    height: Tokens.iconButton
    Button {
        id: button
        visible: slot.shown
        width: Tokens.iconButton
        kind: "icon"
        glyph: slot.glyph
        glyphColor: slot.danger ? Theme.red : "transparent"
        glyphSize: slot.danger ? Tokens.glyph : 0
        rotation: slot.turned ? 90 : 0
        onClicked: slot.clicked()
        HoverHandler { onHoveredChanged: hovered ? Tip.hover(button, slot.tip) : Tip.leave(button) }
    }
}
