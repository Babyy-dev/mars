pragma ComponentBehavior: Bound
import QtQuick

SuggestionList {
    id: mentions

    required property ChatView chatView
    required property MultilineField field
    property var members: null
    property int shutAt: -1
    signal chosen(string name, string id)

    readonly property var typedMention: chatView.mail ? null : mentionAtCursor(field.text, field.input.cursorPosition)
    readonly property var shown: typedMention === null || typedMention.at === shutAt ? [] : matching(typedMention.word)

    entries: shown.map(member => ({ title: member.name, detail: member.id === "all" ? "@all" : "",
                                    face: member.id === "all" ? "@" : member.name.replace(/^~ /, "") }))
    onPicked: index => choose(shown[index])

    function mentionAtCursor(text: string, cursor: int): var {
        const found = text.slice(0, cursor).match(/(?:^|\s)@([^\s@]*)$/)
        return found ? { at: cursor - found[1].length - 1, word: found[1] } : null
    }
    function matching(word: string): var {
        if (members === null)
            return []
        const want = word.toLowerCase()
        return members.filter(member => {
            const name = member.name.replace(/^~ /, "").toLowerCase()
            return want === "" || name.startsWith(want) || name.split(/\s+/).some(part => part.startsWith(want))
                   || (member.id === "all" && "all".startsWith(want))
        })
    }
    function askMembers(): void {
        members = []
        const asked = chatView.key
        Core.call("inbox.call_method", { service: chatView.service, method: "Members", args: [chatView.chatId] }, (ok, answer) => {
            if (asked !== mentions.chatView.key)
                return
            const rows = ok ? (answer.result ?? []).map(pair => ({ id: pair[0], name: pair[1] })) : []
            mentions.members = (mentions.chatView.group ? [{ id: "all", name: "Everyone" }] : []).concat(rows)
        })
    }
    function forget(): void {
        members = null
        shutAt = -1
    }
    function shut(): bool {
        if (!visible)
            return false
        shutAt = typedMention.at
        return true
    }
    function choose(member: var): void {
        const name = member.id === "all" ? "all" : member.name.replace(/^~ /, "")
        const input = field.input
        input.remove(typedMention.at, input.cursorPosition)
        input.insert(input.cursorPosition, `@${name} `)
        if (member.id !== "all")
            chosen(name, member.id)
        field.focusField()
    }
    function key(event: var): bool {
        if (!visible || event.key !== Qt.Key_Escape)
            return steer(event)
        shut()
        event.accepted = true
        return true
    }

    onTypedMentionChanged: if (typedMention !== null && members === null) askMembers()
}
