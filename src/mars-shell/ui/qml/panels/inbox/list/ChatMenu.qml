pragma ComponentBehavior: Bound
import QtQuick

Menu {
    id: chatMenu

    readonly property var muteFor: [[Format.duration(8 * 3600), 8 * 3600], [Format.duration(7 * 86400), 7 * 86400], ["Always", -1]]

    function act(verb: string, chat: var, more: var): void {
        Core.call(verb, Object.assign({ service: chat.service, chat: chat.chat }, more), Core.logged(`inbox: ${verb}`))
    }
    function choicesFor(chat: var): var {
        if (!chat.ts)
            return []
        const out = []
        if (!chat.archived)
            out.push([chat.pinned ? "Unpin" : "Pin", () => act("inbox.pin", chat, { pinned: !chat.pinned })])
        if (chat.muted)
            out.push(["Unmute", () => act("inbox.mute", chat, { seconds: 0 })])
        else
            out.push(["Mute…", ["Mute for", muteFor.map(choice => [choice[0], () => act("inbox.mute", chat, { seconds: choice[1] })])]])
        out.push(null)
        if (chat.unread || chat.marked)
            out.push(["Mark as read", () => act("inbox.mark_read", chat, {})])
        else
            out.push(["Mark as unread", () => act("inbox.mark_unread", chat, {})])
        out.push([chat.archived ? "Unarchive" : "Archive", () => act("inbox.archive", chat, { archived: !chat.archived })])
        if (chat.kind === "mail" && labels.offered)
            out.push(labels.entry(chat.chat, chat.labels ?? []))
        return out
    }
    function offer(chat: var, row: Item, x: real, y: real): void {
        held = row
        if (chat.kind === "mail")
            labels.service = chat.service
        popup(row, x, y, choicesFor(chat), "")
    }

    LabelChoices { id: labels }
}
