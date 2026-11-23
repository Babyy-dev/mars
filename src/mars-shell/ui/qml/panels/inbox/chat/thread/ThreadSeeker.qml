pragma ComponentBehavior: Bound
import QtQuick

Item {
    id: seeker

    required property ChatView chatView
    required property ThreadList thread
    required property Topic rowsTopic
    property string wanted
    property real wantedTs: 0
    property int pages: 0
    property bool mention: false

    function start(messageId: string, ts: real): void {
        wanted = messageId
        wantedTs = ts
        pages = 0
        mention = false
        Qt.callLater(step)
    }
    function toMention(): void {
        wanted = ""
        pages = 0
        mention = true
        Qt.callLater(step)
    }
    function stop(why: string): void {
        wanted = ""
        mention = false
        if (why !== "")
            chatView.complain(why)
    }
    function oldest(): var {
        for (const row of rowsTopic.rows.all())
            if (row.type === "msg")
                return row
        return null
    }
    function newestForYou(): string {
        const rows = rowsTopic.rows.all()
        for (let i = rows.length - 1; i >= 0; --i)
            if (rows[i].type === "msg" && rows[i].for_you)
                return rows[i].id
        return ""
    }
    function step(): void {
        if (wanted === "" && !mention)
            return
        if (rowsTopic.rows.count === 0)
            return
        const found = mention ? newestForYou() : rowsTopic.rows.indexOf(wanted) >= 0 ? wanted : ""
        if (found !== "") {
            stop("")
            thread.reveal(found)
            return
        }
        const first = oldest()
        if (!mention && wantedTs > 0 && first && first.ts < wantedTs)
            return stop("That message isn't kept here any more")
        if (pages >= Tokens.messageSeekPages)
            return stop(mention ? "" : "That message is further back than this goes")
        if (!chatView.chatState.more)
            return stop(mention ? "" : "That message isn't kept here any more")
        if (chatView.chatState.loading)
            return
        pages += 1
        thread.toTop()
        chatView.loadOlder()
    }

    Connections {
        target: seeker.rowsTopic
        function onListChanged() { Qt.callLater(seeker.step) }
    }
    Connections {
        target: seeker.chatView
        function onChatStateChanged() { Qt.callLater(seeker.step) }
        function onKeyChanged() { seeker.stop("") }
    }
}
