pragma ComponentBehavior: Bound
import QtQuick

Column {
    id: find

    required property ChatView chatView
    property var hits: []
    property int at: -1
    property string said
    property int asking: 0
    signal picked(string messageId, real ts)

    visible: false
    topPadding: Tokens.messageGap
    bottomPadding: Tokens.messageRunGap
    spacing: Tokens.messageGap

    function open(): void {
        visible = true
        field.focusField()
    }
    function close(): bool {
        if (!visible)
            return false
        visible = false
        chatView.focusField()
        return true
    }
    function ask(): void {
        const query = field.text.trim()
        asking += 1
        const mine = asking
        if (query === "") {
            hits = []
            said = ""
            return
        }
        Core.call("inbox.search", chatView.args({ query: query }), (ok, answer) => {
            if (mine !== find.asking)
                return
            Core.logged("inbox: search")(ok, answer)
            find.hits = ok ? answer.rows ?? [] : []
            find.said = ok ? answer.said ?? "" : answer.msg ?? ""
        })
    }
    onHitsChanged: at = -1
    function step(by: int): void {
        if (!hits.length)
            return
        at = at < 0 ? (by > 0 ? 0 : hits.length - 1) : (at + by + hits.length) % hits.length
        picked(hits[at].id, hits[at].ts ?? 0)
    }
    function go(hit: var): void {
        find.close()
        find.picked(hit.id, hit.ts ?? 0)
    }

    Connections {
        target: find.chatView
        function onKeyChanged() {
            field.clear()
            find.hits = []
            find.said = ""
        }
    }
    Timer { id: settle; interval: Tokens.findSettleMs; onTriggered: find.ask() }

    Row {
        width: find.width
        spacing: Tokens.controlGap
        Field {
            id: field
            objectName: "inbox.thread.find"
            kind: "search"
            width: parent.width - count.width - close.width - 2 * parent.spacing
            placeholder: "Search this chat"
            onEdited: settle.restart()
            onKeyPressed: event => {
                if (event.key === Qt.Key_Escape) {
                    find.close()
                    event.accepted = true
                } else if (event.key === Qt.Key_Return || event.key === Qt.Key_Enter) {
                    find.step(event.modifiers & Qt.ShiftModifier ? -1 : 1)
                    event.accepted = true
                }
            }
        }
        Txt {
            id: count
            anchors.verticalCenter: parent.verticalCenter
            role: "caption"
            num: true
            text: find.said
        }
        Button {
            id: close
            anchors.verticalCenter: parent.verticalCenter
            kind: "icon"
            glyph: Tokens.glyphClose
            activeFocusOnTab: false
            onClicked: find.close()
            HoverHandler { onHoveredChanged: hovered ? Tip.hover(close, "Close (Escape)") : Tip.leave(close) }
        }
    }
    ScrollBox {
        visible: find.hits.length > 0
        width: find.width
        maxHeight: Tokens.findListMax
        Repeater {
            model: find.hits
            delegate: ListRow {
                id: hit
                required property var modelData
                padX: Tokens.pad
                onClicked: find.go(hit.modelData)
                Row {
                    width: parent.width
                    spacing: Tokens.pad
                    Txt {
                        width: Tokens.findWhenWidth
                        role: "caption"
                        num: true
                        text: hit.modelData.when ?? ""
                    }
                    Txt {
                        width: parent.width - x
                        text: hit.modelData.words ?? ""
                        textFormat: Text.StyledText
                        size: Tokens.secondary
                        wrapMode: Text.WrapAtWordBoundaryOrAnywhere
                        maximumLineCount: Tokens.historyLines
                        elide: Text.ElideRight
                    }
                }
            }
        }
    }
}
