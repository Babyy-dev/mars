pragma ComponentBehavior: Bound
import QtQuick

QtObject {
    id: history

    required property var rows
    required property MultilineField field
    readonly property int kept: 50
    property var sent: []
    property var entries: []
    property int index: -1
    property string stash
    property string shown

    function remember(text: string): void {
        if (text === "")
            return
        sent = [text].concat(sent.filter(t => t !== text)).slice(0, kept)
        index = -1
    }
    function reset(): void { index = -1 }

    function mineInThread(): var {
        const found = []
        const count = rows ? rows.count : 0
        for (let i = count - 1; i >= 0 && found.length < kept; i--) {
            const row = rows.get(i)
            if (row && row.type === "msg" && row.me && (row.text ?? "") !== "")
                found.push(row.text)
        }
        return found
    }
    function onFirstLine(): bool {
        const edit = field.input
        return edit.cursorRectangle.y <= edit.positionToRectangle(0).y
    }
    function onLastLine(): bool {
        const edit = field.input
        return edit.cursorRectangle.y >= edit.positionToRectangle(edit.length).y
    }
    function show(text: string): void {
        shown = text
        field.text = text
        field.input.cursorPosition = text.length
    }

    function older(): bool {
        if (index >= 0 && field.text !== shown)
            index = -1
        if (index < 0) {
            if (!onFirstLine())
                return false
            entries = sent.concat(mineInThread().filter(t => !sent.includes(t)))
            stash = field.text
        }
        if (index + 1 >= entries.length)
            return false
        index += 1
        show(entries[index])
        return true
    }
    function newer(): bool {
        if (index < 0 || field.text !== shown) {
            index = -1
            return false
        }
        if (!onLastLine())
            return false
        index -= 1
        show(index < 0 ? stash : entries[index])
        return true
    }
}
