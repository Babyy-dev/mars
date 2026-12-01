pragma ComponentBehavior: Bound
import QtQuick

FocusScope {
    id: line

    property bool wraps: false
    property bool dimmed: false
    property alias edit: field
    readonly property int mostLines: 3
    readonly property int padY: 2
    readonly property real lineHeight: Math.ceil(metrics.height)
    readonly property real shownLines: wraps ? mostLines : 1
    signal keyPressed(KeyEvent event)
    signal keyReleased(KeyEvent event)

    implicitWidth: 200
    implicitHeight: Math.min(Math.max(field.contentHeight, lineHeight), lineHeight * shownLines) + 2 * padY

    FontMetrics { id: metrics; font: field.font }

    Flickable {
        id: flick
        y: line.padY
        width: line.width
        height: line.height - 2 * line.padY
        contentWidth: field.width
        contentHeight: field.height
        clip: true
        interactive: false

        function keepInSight(r: rect): void {
            if (r.x < contentX)
                contentX = r.x
            else if (r.x + r.width > contentX + width)
                contentX = r.x + r.width - width
            if (r.y < contentY)
                contentY = r.y
            else if (r.y + r.height > contentY + height)
                contentY = r.y + r.height - height
        }

        TextEdit {
            id: field
            width: line.wraps ? flick.width : Math.max(flick.width, implicitWidth)
            focus: true
            wrapMode: line.wraps ? TextEdit.WrapAnywhere : TextEdit.NoWrap
            horizontalAlignment: TextEdit.AlignRight
            textFormat: TextEdit.PlainText
            color: line.dimmed ? Theme.alpha(Theme.fg, Tokens.secondaryAlpha) : Theme.fg
            selectionColor: Tokens.selection
            selectedTextColor: Theme.fg
            font.family: Tokens.fontText
            font.pixelSize: Math.round(Tokens.headline * TextZoom.factor)
            font.weight: Tokens.weight
            font.features: ({ "tnum": 1 })
            renderType: Text.NativeRendering
            selectByMouse: true
            cursorDelegate: Item {}
            Keys.onPressed: event => line.keyPressed(event)
            Keys.onReleased: event => line.keyReleased(event)
            onCursorRectangleChanged: {
                flick.keepInSight(cursorRectangle)
                caret.restart()
            }
            onTextChanged: caret.restart()

            Caret {
                id: caret
                rect: field.cursorRectangle
                on: field.activeFocus && field.selectedText === "" && !field.readOnly
            }
            HoverHandler { cursorShape: Qt.IBeamCursor }
        }
    }
}
