pragma ComponentBehavior: Bound
import QtQuick

Item {
    id: page

    required property string service
    property var rows: []
    property bool loading: false
    property string failed
    property string joining
    property int asking: 0
    signal joined(string chat)
    signal createAsked()

    function load(): void {
        asking += 1
        const mine = asking
        loading = true
        Core.call("inbox.browse", { service: service, query: search.text.trim() }, (ok, answer) => {
            if (mine !== page.asking)
                return
            Core.logged("inbox: browse")(ok, answer)
            page.loading = false
            page.rows = ok ? answer.rows ?? [] : []
            page.failed = ok ? "" : answer.msg ?? ""
        })
    }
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

    Component.onCompleted: {
        load()
        search.focusField()
    }
    Timer { id: settle; interval: Tokens.inboxSearchSettleMs; onTriggered: page.load() }
    Pending { id: waiting; active: page.loading && page.rows.length === 0 }

    Item {
        id: heading
        width: page.width
        height: Math.max(title.implicitHeight, create.implicitHeight)
        Txt {
            id: title
            anchors.verticalCenter: parent.verticalCenter
            leftPadding: Tokens.messageGap
            role: "title"
            text: "Browse channels"
        }
        Button {
            id: create
            objectName: "inbox.browse.create"
            anchors.right: parent.right
            anchors.verticalCenter: parent.verticalCenter
            glyph: Tokens.glyphPlus
            text: "New channel"
            onClicked: page.createAsked()
        }
    }
    Field {
        id: search
        objectName: "inbox.browse.search"
        y: heading.height + Tokens.pad
        width: page.width
        kind: "search"
        placeholder: "Search channels"
        onTextChanged: settle.restart()
    }
    Txt {
        id: failure
        visible: page.failed !== ""
        y: search.y + search.height + Tokens.pad
        width: page.width
        leftPadding: Tokens.messageGap
        role: "error"
        text: page.failed
        wrapMode: Text.Wrap
    }
    ScrollBox {
        y: (failure.visible ? failure.y + failure.height : search.y + search.height) + Tokens.pad
        width: page.width
        height: page.height - y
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
    Spinner {
        anchors.horizontalCenter: parent.horizontalCenter
        y: search.y + search.height + Tokens.inboxVacancyAbove
        visible: waiting.shown
        spinning: waiting.shown
    }
    Txt {
        visible: !page.loading && page.rows.length === 0 && page.failed === ""
        anchors.horizontalCenter: parent.horizontalCenter
        y: search.y + search.height + Tokens.inboxVacancyAbove
        width: page.width - 2 * Tokens.cardPad
        role: "sub"
        text: search.text.trim() !== "" ? `No channels match “${search.text.trim()}”.` : "No channels to join."
        horizontalAlignment: Text.AlignHCenter
        wrapMode: Text.Wrap
    }
}
