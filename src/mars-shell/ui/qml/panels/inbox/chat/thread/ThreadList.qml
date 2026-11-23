pragma ComponentBehavior: Bound
import QtQuick

Elastic {
    id: thread

    required property ChatView chatView
    required property Topic rowsTopic
    readonly property alias view: listView
    readonly property real fromEnd: lastY() - listView.contentY
    readonly property bool far: fromEnd > listView.height * Tokens.messageAwayScreens
    property bool stuck: true
    readonly property bool scrolledOnPurpose: scrolling || listView.moving || glide.running
    property bool landed: false
    property bool moving: false
    property string lit: ""
    property int unseen: 0
    property string lastSeenId: ""
    property string heldRow: ""
    property real heldY: 0

    flickable: listView
    reach: height * Tokens.messageMoreScreens

    signal olderWanted()

    function settle(): void {
        if (moving || scrolling)
            return
        if (!landed) {
            land()
            return
        }
        if (stuck)
            moveTo(lastY())
    }
    function moveTo(y: real): void {
        moving = true
        listView.contentY = y
        moving = false
    }
    function land(): void {
        if (!rowsTopic.ready || !rowsTopic.rows || listView.count === 0)
            return
        landed = true
        const unreadAt = rowsTopic.rows.indexOf("#unread")
        listView.positionViewAtEnd()
        if (unreadAt < 0)
            return
        listView.positionViewAtIndex(unreadAt, ListView.Beginning)
        const target = listView.contentY - Tokens.messageLandAbove
        if (target < lastY() - Tokens.messageNearBottom) {
            stuck = false
            moveTo(Math.max(thread.firstY(), target))
        } else {
            moveTo(lastY())
        }
    }
    function reset(): void {
        landed = false
        stuck = true
        unseen = 0
        lastSeenId = ""
        glide.stop()
    }
    function toLatest(): void {
        const end = lastY()
        if (end - listView.contentY > listView.height * Tokens.messageFarScreens) {
            glide.stop()
            moveTo(end - listView.height * Tokens.messageLandScreens)
        }
        glide.to(end, true)
        unseen = 0
    }
    function reveal(rowId: string): bool {
        const index = rowsTopic.rows.indexOf(rowId)
        if (index < 0)
            return false
        stuck = false
        listView.positionViewAtIndex(index, ListView.Center)
        lit = rowId
        flash.restart()
        return true
    }
    function follow(): void {
        glide.stop()
        stuck = true
        Qt.callLater(settle)
    }
    function toTop(): void {
        stuck = false
        moveTo(firstY())
    }
    function noteArrival(): void {
        if (!rowsTopic.rows)
            return
        const count = rowsTopic.rows.count
        const last = count > 0 ? rowsTopic.rows.get(count - 1) : null
        const message = last && last.type === "typing" && count > 1 ? rowsTopic.rows.get(count - 2) : last
        if (!message || message.type !== "msg" || message.id === lastSeenId)
            return
        if (lastSeenId !== "" && !stuck && !message.me)
            unseen += 1
        lastSeenId = message.id
    }

    function firstMessageInView(): ThreadRow {
        const top = Math.max(listView.contentY, listView.originY)
        for (let index = listView.indexAt(listView.width / 2, top); index >= 0 && index < listView.count; ++index) {
            const row = listView.itemAtIndex(index) as ThreadRow
            if (!row || row.y > listView.contentY + listView.height)
                return null
            if (row.type === "msg")
                return row
        }
        return null
    }
    function holdTopRow(): void {
        if (heldRow !== "" || stuck)
            return
        const row = firstMessageInView()
        if (!row)
            return
        heldRow = row.rowId
        heldY = row.y
    }
    function keepTopRow(): void {
        const index = rowsTopic.rows.indexOf(heldRow)
        heldRow = ""
        if (index < 0)
            return
        const offset = heldY - listView.contentY
        moving = true
        moveKeepingSpeed(() => {
            listView.forceLayout()
            if (!listView.itemAtIndex(index))
                listView.positionViewAtIndex(index, ListView.Beginning)
            const row = listView.itemAtIndex(index)
            if (row)
                listView.contentY = row.y - offset
        })
        moving = false
    }

    onStuckChanged: if (stuck) unseen = 0
    onStartReached: if (landed) olderWanted()

    Timer { id: flash; interval: Tokens.messageFlashMs; onTriggered: thread.lit = "" }

    Glide { id: glide; flickable: listView }

    ListView {
        id: listView
        width: thread.width
        height: thread.height
        model: thread.rowsTopic.rows
        cacheBuffer: thread.chatView.mail ? Tokens.mailKeepRows : Math.max(0, height * 2)
        clip: true
        opacity: thread.landed ? 1 : 0
        topMargin: Tokens.messageListTop
        bottomMargin: Tokens.messageListBottom
        boundsBehavior: Flickable.StopAtBounds
        acceptedButtons: Qt.NoButton
        reuseItems: false
        onContentHeightChanged: Qt.callLater(thread.settle)
        onHeightChanged: Qt.callLater(thread.settle)
        onCountChanged: {
            thread.noteArrival()
            Qt.callLater(thread.settle)
        }
        onMovementStarted: glide.stop()
        onMovementEnded: {
            if (!thread.landed)
                return
            thread.stuck = thread.fromEnd <= Tokens.messageNearBottom
            Qt.callLater(thread.settle)
        }
        onContentYChanged: {
            if (thread.moving || !thread.landed)
                return
            if (thread.scrolledOnPurpose)
                thread.stuck = thread.fromEnd <= Tokens.messageNearBottom
        }
        delegate: ThreadRow {
            width: listView.width - 2 * Tokens.messageListSide
            x: Tokens.messageListSide
            chatView: thread.chatView
            lit: thread.lit
        }
    }

    Connections {
        target: thread.rowsTopic.rows
        function onRowsAboutToBeInserted(): void { thread.holdTopRow() }
    }
    Connections {
        target: listView.Window.window
        enabled: thread.heldRow !== ""
        function onAfterAnimating(): void { thread.keepTopRow() }
    }

    ScrollIndicator { flickable: listView }
}
