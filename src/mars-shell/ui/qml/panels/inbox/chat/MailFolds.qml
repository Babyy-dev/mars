pragma ComponentBehavior: Bound
import QtQuick

QtObject {
    id: folds

    required property Topic rowsTopic
    property var chosen: ({})
    property var quotesShown: ({})

    function openUnchosen(index: int): bool {
        const rows = rowsTopic.rows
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
    function quoteShown(messageId: string): bool { return !!quotesShown[messageId] }
    function showQuote(messageId: string, shown: bool): void {
        const next = Object.assign({}, quotesShown)
        next[messageId] = shown
        quotesShown = next
    }
    function forget(): void {
        chosen = ({})
        quotesShown = ({})
    }
}
