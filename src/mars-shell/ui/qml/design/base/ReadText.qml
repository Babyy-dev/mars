pragma ComponentBehavior: Bound
import QtQuick

TextEdit {
    id: read

    property string shown
    property bool rich: false
    property bool mono: false
    property color linkColor: Theme.accent
    property real size: Tokens.body

    text: rich ? `<style>a { color: ${linkColor}; } img { vertical-align: middle; }</style>${shown}` : shown
    textFormat: rich ? TextEdit.RichText : TextEdit.PlainText
    readOnly: true
    selectByMouse: true
    activeFocusOnPress: false
    wrapMode: TextEdit.WrapAtWordBoundaryOrAnywhere
    color: Theme.fg
    selectionColor: Tokens.selection
    selectedTextColor: Theme.fg
    font.family: mono ? Tokens.fontMono : Tokens.fontText
    font.pixelSize: Math.round(size * TextZoom.factor)
    font.weight: Tokens.weight
    renderType: Text.NativeRendering

    function linkUnder(from: Item, x: real, y: real): string {
        const point = mapFromItem(from, x, y)
        return visible ? linkAt(point.x, point.y) : ""
    }

    onSelectedTextChanged: if (selectedText !== "" && !activeFocus) forceActiveFocus()
    Keys.onEscapePressed: event => {
        event.accepted = selectedText !== ""
        deselect()
    }

    HoverHandler { cursorShape: read.hoveredLink !== "" ? Qt.PointingHandCursor : Qt.IBeamCursor }
}
