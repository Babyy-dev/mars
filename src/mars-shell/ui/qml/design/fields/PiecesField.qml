pragma ComponentBehavior: Bound
import QtQuick

FocusScope {
    id: field

    property var pieces: [{ text: "" }]
    property var pillLabel: entry => ""
    property string label
    property int caretRun: 0
    property int caretAt: 0
    property real scrolled: 0
    readonly property bool focused: activeFocus
    readonly property int last: pieces.length - 1
    readonly property int edge: 1
    readonly property int caretRoom: 2
    readonly property int pillGap: 2
    readonly property int pillInset: 5
    signal edited()
    signal pillTapped(int index, Item pill)
    signal keyPressed(var event)

    function isPill(entry: var): bool { return entry.piece !== undefined }
    function reset(entries: var): void {
        const out = [{ text: "" }]
        for (const entry of entries) {
            if (isPill(entry))
                out.push(entry, { text: "" })
            else
                out[out.length - 1] = { text: out[out.length - 1].text + entry.text }
        }
        pieces = []
        pieces = out
        caretRun = out.length - 1
        caretAt = out[caretRun].text.length
        scrolled = 0
    }
    function inputAt(run: int): TextInput {
        const part = parts.itemAt(run) as Loader
        return part ? part.item as TextInput : null
    }
    function focusField(): void { focusRun(Math.min(caretRun, last), caretAt) }
    function focusRun(run: int, at: int): void {
        const input = inputAt(run)
        if (!input)
            return
        caretRun = run
        caretAt = Math.min(at, input.length)
        input.forceActiveFocus()
        input.cursorPosition = caretAt
    }
    function noteCaret(run: int, input: TextInput): void {
        caretRun = run
        caretAt = input.cursorPosition
        keepCaret()
    }
    function keepCaret(): void {
        const part = parts.itemAt(caretRun)
        const input = inputAt(caretRun)
        if (!part || !input || !input.activeFocus)
            return
        const caretX = part.x + input.cursorRectangle.x
        if (caretX < scrolled)
            scrolled = caretX
        else if (caretX + caretRoom > scrolled + box.width)
            scrolled = caretX + caretRoom - box.width
    }
    function setRunText(run: int, text: string): void {
        pieces[run] = { text: text }
        edited()
    }
    function restructure(next: var, run: int, at: int): void {
        pieces = next
        edited()
        focusRun(run, at)
    }
    function insert(entry: var): void {
        const run = Math.min(caretRun, last)
        const text = pieces[run].text
        const before = text.slice(0, caretAt)
        const after = text.slice(caretAt)
        const lead = before === "" || before.endsWith(" ") ? before : before + " "
        const trail = after.startsWith(" ") ? after : " " + after
        restructure(pieces.slice(0, run).concat([{ text: lead }, entry, { text: trail }], pieces.slice(run + 1)), run + 2, 1)
    }
    function remove(index: int): void {
        const left = pieces[index - 1].text
        restructure(pieces.slice(0, index - 1).concat([{ text: left + pieces[index + 1].text }], pieces.slice(index + 2)),
                    index - 1, left.length)
    }
    function replace(index: int, entry: var): void {
        pieces = pieces.map((old, at) => at === index ? entry : old)
        edited()
    }
    function steer(run: int, input: TextInput, event: var): void {
        const plain = !(event.modifiers & (Qt.ShiftModifier | Qt.ControlModifier | Qt.AltModifier))
        const atStart = input.cursorPosition === 0 && input.selectedText === ""
        const atEnd = input.cursorPosition === input.length && input.selectedText === ""
        if (event.key === Qt.Key_Backspace && atStart && run > 0)
            remove(run - 1)
        else if (event.key === Qt.Key_Delete && atEnd && run < last)
            remove(run + 1)
        else if (event.key === Qt.Key_Left && plain && atStart && run > 0)
            focusRun(run - 2, pieces[run - 2].text.length)
        else if (event.key === Qt.Key_Right && plain && atEnd && run < last)
            focusRun(run + 2, 0)
        else if (event.key === Qt.Key_Home && plain)
            focusRun(0, 0)
        else if (event.key === Qt.Key_End && plain)
            focusRun(last, pieces[last].text.length)
        else if (event.key === Qt.Key_Return || event.key === Qt.Key_Enter)
            keyPressed(event)
        else {
            keyPressed(event)
            return
        }
        event.accepted = true
    }
    function placeCaret(x: real): void {
        let nearest = last
        let distance = Infinity
        for (let run = 0; run <= last; run += 2) {
            const part = parts.itemAt(run)
            const away = Math.max(part.x - x, x - part.x - part.width, 0)
            if (away < distance) {
                nearest = run
                distance = away
            }
        }
        const input = inputAt(nearest)
        focusRun(nearest, input.positionAt(x - parts.itemAt(nearest).x, input.height / 2))
    }

    implicitWidth: 200
    implicitHeight: Tokens.fieldHeight
    activeFocusOnTab: true
    onActiveFocusChanged: {
        if (activeFocus && Window.activeFocusItem === field)
            focusField()
    }

    RoundedBox {
        id: ground
        anchors.fill: parent
        radius: Tokens.control
        color: Theme.alpha(Theme.fg, field.focused ? Tokens.fillFocus : Tokens.fill)
        border.width: field.edge
        border.color: field.focused ? Theme.alpha(Theme.accent, Tokens.focusAlpha) : Theme.alpha(Theme.accent, 0)
        Behavior on color { ColorAnimation { duration: Tokens.stateMs } }
        Behavior on border.color { ColorAnimation { duration: Tokens.stateMs } }

        HoverHandler { cursorShape: Qt.IBeamCursor }
        TapHandler {
            gesturePolicy: TapHandler.ReleaseWithinBounds
            onTapped: (eventPoint, button) => field.placeCaret(eventPoint.position.x - box.x - row.x)
        }

        Item {
            id: box
            x: Tokens.fieldPad + field.edge
            width: ground.width - 2 * x
            height: ground.height
            clip: true

            Row {
                id: row
                x: -Math.max(0, Math.min(field.scrolled, implicitWidth - box.width))
                height: box.height
                onPositioningComplete: field.keepCaret()

                Repeater {
                    id: parts
                    model: field.pieces.length
                    delegate: Loader {
                        id: part
                        required property int index
                        sourceComponent: index % 2 === 0 ? runPart : pillPart

                        Component {
                            id: runPart
                            TextInput {
                                id: typed
                                width: implicitWidth + field.caretRoom
                                height: box.height
                                activeFocusOnTab: false
                                verticalAlignment: TextInput.AlignVCenter
                                color: Theme.fg
                                selectionColor: Tokens.selection
                                selectedTextColor: Theme.fg
                                font.family: Tokens.fontText
                                font.pixelSize: Math.round(Tokens.body * TextZoom.factor)
                                font.weight: Tokens.weight
                                renderType: Text.NativeRendering
                                selectByMouse: true
                                cursorDelegate: Item {}
                                Accessible.name: field.label
                                Component.onCompleted: text = field.pieces[part.index]?.text ?? ""
                                Keys.onPressed: event => field.steer(part.index, typed, event)
                                onTextEdited: field.setRunText(part.index, text)
                                onTextChanged: caret.restart()
                                onCursorPositionChanged: {
                                    caret.restart()
                                    if (activeFocus)
                                        field.noteCaret(part.index, typed)
                                }
                                onCursorRectangleChanged: field.keepCaret()
                                onActiveFocusChanged: {
                                    if (activeFocus)
                                        field.noteCaret(part.index, typed)
                                }

                                Caret {
                                    id: caret
                                    rect: typed.cursorRectangle
                                    on: typed.activeFocus && typed.selectedText === ""
                                }
                            }
                        }
                        Component {
                            id: pillPart
                            Item {
                                width: pill.implicitWidth + 2 * field.pillGap
                                height: box.height
                                PiecePill {
                                    id: pill
                                    x: field.pillGap
                                    height: box.height - 2 * field.pillInset
                                    anchors.verticalCenter: parent.verticalCenter
                                    text: field.pillLabel(field.pieces[part.index] ?? {})
                                    onTapped: field.pillTapped(part.index, pill)
                                }
                            }
                        }
                    }
                }
            }
        }
    }
}
