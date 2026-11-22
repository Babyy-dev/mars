pragma ComponentBehavior: Bound
import QtQuick

InboxPage {
    id: page

    required property string service
    property string joining
    signal joined(string chat)
    signal createAsked()

    title: "Browse channels"
    verb: "inbox.browse"
    args: ({ service: service, query: search.text.trim() })
    stateY: search.y + search.height
    emptyText: search.text.trim() !== "" ? `No channels match “${search.text.trim()}”.` : "No channels to join."

    function join(row: var): void {
        joining = row.chat
        Core.call("inbox.join", { service: service, chat: row.chat }, (ok, answer) => {
            page.joining = ""
            Core.logged("inbox: join")(ok, answer)
            if (ok)
                page.joined(row.chat)
            else
                page.failed = `Couldn't join ${row.name}: ${answer.msg ?? ""}`
        })
    }

    Component.onCompleted: search.focusField()
    Timer { id: settle; interval: Tokens.inboxSearchSettleMs; onTriggered: page.load() }

    trailing: Button {
        id: create
        objectName: "inbox.browse.create"
        glyph: Tokens.glyphPlus
        text: "New channel"
        onClicked: page.createAsked()
    }

    Field {
        id: search
        objectName: "inbox.browse.search"
        width: parent.width
        kind: "search"
        placeholder: "Search channels"
        onTextChanged: settle.restart()
    }
    ScrollBox {
        y: search.y + search.height + Tokens.pad
        width: parent.width
        height: parent.height - y
        maxHeight: height
        Group {
            width: parent.width
            visible: page.rows.length > 0
            Repeater {
                model: page.rows
                SettingsRow {
                    id: channel
                    required property var modelData
                    objectName: "inbox.browse." + modelData.chat
                    size: "tall"
                    lead: modelData.private ? Tokens.glyphLocked : Tokens.glyphChannel
                    title: modelData.name ?? ""
                    sub: [modelData.members_line ?? "", modelData.about ?? ""].filter(part => part !== "").join(" · ")
                    tip: modelData.about ?? ""
                    trail: Component {
                        Button {
                            kind: "plain"
                            filled: true
                            enabled: page.joining === ""
                            text: page.joining === channel.modelData.chat ? "Joining…" : "Join"
                            onClicked: page.join(channel.modelData)
                        }
                    }
                }
            }
        }
    }
}
