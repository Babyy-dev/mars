pragma ComponentBehavior: Bound
import QtQuick

Column {
    id: chatRows
    required property var rows
    property string chosenId: ""
    property var drafts: ({})
    signal picked(var chat)
    signal menuAsked(var chat, Item row, real x, real y)
    signal meAsked(var me, Item row)

    width: parent ? parent.width : implicitWidth

    Repeater {
        model: chatRows.rows
        delegate: Loader {
            id: slot
            required property var modelData
            required property int index
            readonly property var entry: modelData.row ?? modelData
            width: chatRows.width
            sourceComponent: entry.type === "chat" ? chatLine
                           : entry.type === "me" ? meLine
                           : entry.type === "heading" ? headingLine
                           : entry.type === "vacancy" ? vacancyLine : null
            Component {
                id: chatLine
                ChatRow {
                    id: line
                    objectName: "inbox.chat." + slot.entry.chat
                    chat: slot.entry
                    draft: chatRows.drafts[slot.entry.id] ?? (chosen ? "" : slot.entry.draft ?? "")
                    chosen: chatRows.chosenId === slot.entry.id
                    onPicked: chatRows.picked(slot.entry)
                    onMenuAsked: (x, y) => chatRows.menuAsked(slot.entry, line, x, y)
                }
            }
            Component {
                id: meLine
                MeRow {
                    id: you
                    objectName: "inbox.me"
                    row: slot.entry
                    service: slot.entry.service ?? ""
                    onClicked: chatRows.meAsked(you.me, you)
                }
            }
            Component {
                id: headingLine
                Header { first: slot.index === 0; text: slot.entry.text ?? "" }
            }
            Component {
                id: vacancyLine
                Txt {
                    role: "sub"
                    width: chatRows.width
                    topPadding: Tokens.inboxVacancyAbove
                    leftPadding: Tokens.inboxVacancySide
                    rightPadding: Tokens.inboxVacancySide
                    horizontalAlignment: Text.AlignHCenter
                    wrapMode: Text.WordWrap
                    text: slot.entry.text ?? ""
                }
            }
        }
    }
}
