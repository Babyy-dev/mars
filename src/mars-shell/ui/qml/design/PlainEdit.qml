pragma ComponentBehavior: Bound
import QtQuick

FocusScope {
    id: plain

    property alias text: edit.text
    property alias readOnly: edit.readOnly
    property alias input: edit
    property color color: Theme.fg
    readonly property bool focused: edit.activeFocus
    readonly property int padX: 4
    readonly property int padY: 2
    signal keyPressed(var event)

    implicitWidth: 200
    implicitHeight: edit.contentHeight + 2 * padY

    TextEdit {
        id: edit
        x: plain.padX
        y: plain.padY
        width: plain.width - 2 * plain.padX
        focus: true
        wrapMode: TextEdit.WrapAtWordBoundaryOrAnywhere
        color: plain.color
        selectionColor: Theme.alpha(Theme.fg, 2 * Tokens.selected)
        selectedTextColor: plain.color
        selectByMouse: true
        font.family: Tokens.fontText
        font.pixelSize: Math.round(Tokens.body * TextZoom.factor)
        renderType: Text.NativeRendering
        cursorDelegate: Item {}
        Keys.onPressed: event => plain.keyPressed(event)
        onTextChanged: caret.restart()
        onCursorPositionChanged: caret.restart()

        Caret {
            id: caret
            rect: edit.cursorRectangle
            on: edit.activeFocus && edit.selectedText === "" && !edit.readOnly
        }
        HoverHandler { cursorShape: Qt.IBeamCursor }
    }
}
