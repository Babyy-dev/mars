pragma ComponentBehavior: Bound
import QtQuick

FocusScope {
    id: page

    property string error
    property string failedThing
    property string title
    property string glyph
    property bool titled: true
    property bool listShown: true
    property bool saveBarShown: false
    property real reach: 0
    property var lastSent: ({})
    readonly property int revealWaitMs: 1500
    readonly property int revealSteadyMs: 64
    default property alias rows: content.data
    property alias head: headBox.data
    property alias titleTrail: titleTrailBox.data
    property alias aside: asideBox.data
    readonly property ScrollBox scroller: list
    readonly property Item pin: pinBox
    readonly property real pinLine: edges.fade
    readonly property real contentWidth: Math.min(width - 2 * Tokens.settingsPaneX, Tokens.settingsContentMax)
    readonly property real inset: Math.round((width - contentWidth) / 2)
    signal endReached()

    function run(verb: string, args: var, then: var): void {
        runFor(verb, verb, args, then)
    }
    function runFor(thing: string, verb: string, args: var, then: var): void {
        Core.call(verb, args, replyCallback(thing, then))
    }
    function launch(verb: string, args: var, then: var): void {
        Launch.call(verb, args, replyCallback(verb, then))
    }
    function replyCallback(thing: string, then: var): var {
        if (failedThing === thing)
            showFailure("", "")
        const sent = (lastSent[thing] ?? 0) + 1
        lastSent[thing] = sent
        return (ok, reply) => {
            if (then)
                then(ok, reply)
            if (!ok && page.lastSent[thing] === sent)
                page.showFailure(thing, Format.failure(reply))
        }
    }
    function showFailure(thing: string, failure: string): void {
        failedThing = thing
        error = failure
    }
    function reveal(rowTitle: string): void {
        stopRevealing()
        if (rowTitle === "")
            return
        revealState.title = rowTitle
        revealTimer.interval = revealWaitMs
        revealTimer.start()
        lookForRow()
    }
    function stopRevealing(): void {
        revealTimer.stop()
        revealState.title = ""
        revealState.following = null
    }
    function lookForRow(): void {
        if (!visible)
            return
        const found = shownTitled(content, revealState.title)
        if (found === null)
            return
        revealState.following = found
        bringIntoView(found)
        flashOver(found)
        revealTimer.interval = revealSteadyMs
        revealTimer.restart()
    }
    function followRow(): void {
        if (!revealState.following.visible) {
            stopRevealing()
            return
        }
        bringIntoView(revealState.following)
        revealTimer.restart()
    }
    function revealTimedOut(): void {
        if (revealState.following === null) {
            const near = nearestShown(revealState.title)
            if (near !== null)
                bringIntoView(near)
            else
                list.toTop()
        }
        stopRevealing()
    }
    function bringIntoView(item: Item): void {
        for (let at = item.parent; at !== null && at !== content; at = at.parent)
            (at as Column)?.forceLayout()
        list.reveal(item, true)
    }
    function flashOver(item: Item): void {
        flasher.parent = (item as SettingsRow)?.flashArea ?? (item as Header)?.flashArea
        flasher.play()
    }
    function nearestShown(rowTitle: string): Item {
        const hidden = itemTitled(content, rowTitle)
        for (let at = hidden?.parent ?? null; at !== null && at !== content; at = at.parent) {
            if (at.visible)
                return at
        }
        return null
    }
    function itemTitled(item: Item, rowTitle: string): Item {
        for (let at = 0; at < item.children.length; ++at) {
            const child = item.children[at]
            if ((child as SettingsRow)?.title === rowTitle || (child as Header)?.text === rowTitle)
                return child
            const inner = itemTitled(child, rowTitle)
            if (inner !== null)
                return inner
        }
        return null
    }
    function shownTitled(item: Item, rowTitle: string): Item {
        for (let at = 0; at < item.children.length; ++at) {
            const child = item.children[at]
            if (!child.visible)
                continue
            if ((child as SettingsRow)?.title === rowTitle || (child as Header)?.text === rowTitle)
                return child
            const inner = shownTitled(child, rowTitle)
            if (inner !== null)
                return inner
        }
        return null
    }

    onVisibleChanged: {
        if (!visible)
            stopRevealing()
        else if (revealState.title !== "" && revealState.following === null)
            lookForRow()
    }

    QtObject {
        id: revealState
        property string title
        property Item following: null
    }
    Timer {
        id: revealTimer
        onTriggered: page.revealTimedOut()
    }
    Connections {
        target: content
        enabled: revealTimer.running
        function onImplicitHeightChanged(): void {
            if (revealState.following === null)
                page.lookForRow()
            else
                page.followRow()
        }
    }
    Connections {
        target: page.Window.window
        enabled: revealTimer.running
        function onActiveFocusItemChanged(): void {
            if (page.activeFocus)
                page.stopRevealing()
        }
    }
    RowFlash {
        id: flasher
        readonly property RoundedBox shape: parent as RoundedBox
        anchors.fill: parent
        topLeftRadius: shape?.topLeftRadius ?? 0
        topRightRadius: shape?.topRightRadius ?? 0
        bottomLeftRadius: shape?.bottomLeftRadius ?? 0
        bottomRightRadius: shape?.bottomRightRadius ?? 0
    }

    PageTitle {
        id: pageTitle
        x: page.inset + Tokens.pad
        y: Tokens.settingsPaneX
        visible: page.titled && page.title !== ""
        glyph: page.glyph
        text: page.title
    }
    Item {
        id: headBox
        x: page.inset
        y: pageTitle.visible ? pageTitle.y + pageTitle.height + (height > 0 ? Tokens.groupGap : 0) : Tokens.settingsPaneX
        width: page.contentWidth
        height: childrenRect.y + childrenRect.height
    }
    Txt {
        id: banner
        x: page.inset + Tokens.pad
        y: headBox.y + headBox.height
        width: Math.min(page.contentWidth - 2 * Tokens.pad, Tokens.readWidth)
        topPadding: Tokens.pad
        visible: text !== ""
        role: "danger"
        wrapMode: Text.Wrap
        text: page.error
    }
    FadeEdges {
        id: edges
        y: banner.y + (banner.visible ? banner.implicitHeight : 0)
        width: page.width
        height: page.height - y
        fade: Tokens.groupGap
        hold: pinBox.height > 0 ? fade + pinBox.height : 0
        ScrollBox {
            id: list
            anchors.fill: parent
            maxHeight: height
            visible: page.listShown
            reach: page.reach
            onEndReached: page.endReached()
            Column {
                id: content
                x: page.inset
                width: page.contentWidth
                topPadding: edges.fade
                bottomPadding: Tokens.settingsPaneBottom + (page.saveBarShown ? Tokens.saveBarRoom : 0)
            }
        }
    }
    MouseArea {
        y: edges.y
        width: page.width
        height: edges.hold
        enabled: edges.hold > 0
        acceptedButtons: Qt.AllButtons
        hoverEnabled: true
        Item {
            id: pinBox
            x: page.inset
            y: edges.fade
            width: page.contentWidth
            height: childrenRect.height
        }
    }
    Item {
        id: titleTrailBox
        x: page.inset + page.contentWidth - width
        y: pageTitle.y + (pageTitle.height - height) / 2
        width: childrenRect.x + childrenRect.width
        height: childrenRect.y + childrenRect.height
        visible: pageTitle.visible
    }
    Item {
        id: asideBox
        anchors.fill: parent
    }
    MouseArea {
        anchors.fill: parent
        enabled: revealTimer.running
        acceptedButtons: Qt.AllButtons
        onPressed: mouse => {
            page.stopRevealing()
            mouse.accepted = false
        }
        onWheel: wheel => {
            page.stopRevealing()
            wheel.accepted = false
        }
    }
}
