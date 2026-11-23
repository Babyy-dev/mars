pragma ComponentBehavior: Bound
import QtQuick

QtObject {
    id: folds

    required property Topic rowsTopic
    property var chosen: ({})
    property var partsShown: ({})

    function openUnchosen(index: int): bool {
        const rows = rowsTopic.rows
        if (!rows)
            return false
        const unreadAt = rows.indexOf("#unread")
        return index === rows.count - 1 || (unreadAt >= 0 && index > unreadAt)
    }
    function shownOpen(messageId: string, index: int): bool {
        return chosen[messageId] ?? openUnchosen(index)
    }
    function choose(messageId: string, open: bool): void {
        const next = Object.assign({}, chosen)
        next[messageId] = open
        chosen = next
    }
    function partShown(part: string, messageId: string): bool { return !!partsShown[`${part}/${messageId}`] }
    function showPart(part: string, messageId: string, shown: bool): void {
        const next = Object.assign({}, partsShown)
        next[`${part}/${messageId}`] = shown
        partsShown = next
    }
    function forget(): void {
        chosen = ({})
        partsShown = ({})
    }
}
