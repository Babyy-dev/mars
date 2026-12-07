pragma ComponentBehavior: Bound
import QtQuick

SuggestionList {
    id: offer

    required property MultilineField field
    property int shutAt: -1
    property var found: []

    readonly property var typedWord: wordAtCursor(field.text, field.input.cursorPosition)
    readonly property string asked: typedWord === null || typedWord.at === shutAt ? "" : typedWord.word

    entries: found.map(emoji => ({ title: emoji.name, glyph: emoji.glyph }))
    onPicked: index => choose(found[index])
    onAskedChanged: suggest()
    onTypedWordChanged: if (typedWord === null) shutAt = -1

    function wordAtCursor(text: string, cursor: int): var {
        const typed = text.slice(0, cursor).match(/(?:^|\s):([a-z0-9_+\-]{2,})$/i)
        return typed ? { at: cursor - typed[1].length - 1, word: typed[1] } : null
    }
    function suggest(): void {
        if (asked === "") {
            found = []
            return
        }
        const word = asked
        Core.call("emoji.suggest", { word: word }, (ok, answer) => {
            if (word === offer.asked)
                offer.found = ok ? answer.items : []
        })
    }
    function forget(): void {
        shutAt = -1
    }
    function shut(): bool {
        if (!visible)
            return false
        shutAt = typedWord.at
        return true
    }
    function choose(emoji: var): void {
        const input = field.input
        input.remove(typedWord.at, input.cursorPosition)
        input.insert(input.cursorPosition, emoji.glyph)
        Core.call("emoji.use", { glyph: emoji.id }, Core.logged("inbox: emoji use"))
        field.focusField()
    }
    function key(event: var): bool {
        if (!visible || event.key !== Qt.Key_Escape)
            return steer(event)
        shut()
        event.accepted = true
        return true
    }
}
