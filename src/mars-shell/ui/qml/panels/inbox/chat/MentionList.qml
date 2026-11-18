pragma ComponentBehavior: Bound
import QtQuick

ScrollBox {
    id: mentions

    required property ChatView chatView
    required property MultilineField field
    property var members: null
    property int shutAt: -1
    property int chosenIndex: 0
    signal chosen(string name, string id)

    readonly property var typedMention: chatView.mail ? null : mentionAtCursor(field.text, field.input.cursorPosition)
    readonly property var shown: typedMention === null || typedMention.at === shutAt ? [] : matching(typedMention.word)

    visible: shown.length > 0
    height: visible ? implicitHeight : 0
    maxHeight: Tokens.mentionRow * Tokens.mentionRowsShown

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
        if (!visible)
            return false
        if (event.key === Qt.Key_Up || event.key === Qt.Key_Down) {
            chosenIndex = (chosenIndex + (event.key === Qt.Key_Up ? -1 : 1) + shown.length) % shown.length
            intoView(chosenIndex * Tokens.mentionRow, (chosenIndex + 1) * Tokens.mentionRow, false)
        } else if (event.key === Qt.Key_Tab || event.key === Qt.Key_Return || event.key === Qt.Key_Enter) {
            choose(shown[Math.min(chosenIndex, shown.length - 1)])
        } else if (event.key === Qt.Key_Escape) {
            shut()
        } else {
            return false
        }
        event.accepted = true
        return true
    }

    onShownChanged: chosenIndex = 0
    onTypedMentionChanged: if (typedMention !== null && members === null) askMembers()

    Repeater {
        model: mentions.shown
        delegate: ListRow {
            id: member
            required property var modelData
            required property int index
            height: Tokens.mentionRow
            padX: Tokens.gap
            selected: index === mentions.chosenIndex
            onClicked: mentions.choose(modelData)
            Row {
                width: parent.width
                height: parent.height
                spacing: Tokens.pad
                Avatar {
                    anchors.verticalCenter: parent.verticalCenter
                    size: Tokens.mentionFace
                    name: member.modelData.id === "all" ? "@" : member.modelData.name.replace(/^~ /, "")
                }
                Txt {
                    anchors.verticalCenter: parent.verticalCenter
                    width: parent.width - x - (all.visible ? all.width + parent.spacing : 0)
                    text: member.modelData.name
                    elide: Text.ElideRight
                }
                Txt {
                    id: all
                    visible: member.modelData.id === "all"
                    anchors.verticalCenter: parent.verticalCenter
                    role: "sub"
                    text: "@all"
                }
            }
        }
    }
}
