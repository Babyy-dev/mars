pragma ComponentBehavior: Bound
import QtQuick

Elastic {
    id: box

    property real maxHeight: 1e6
    property alias spacing: column.spacing
    property alias flick: scroller
    default property alias rows: column.data
    readonly property real contentHeight: column.implicitHeight
    readonly property real indicatorRoom: indicator.room
    readonly property real viewTop: scroller.contentY
    readonly property real viewBottom: scroller.contentY + scroller.height

    implicitWidth: column.implicitWidth
    implicitHeight: Math.min(column.implicitHeight, maxHeight)
    flickable: scroller

    function topOf(item: Item): real {
        let top = 0
        for (let at = item; at !== null && at !== column; at = at.parent)
            top += at.y
        return top
    }
    function intoView(top: real, bottom: real, animate: bool): void { glide.intoView(top, bottom, animate) }
    function reveal(item: Item, animate: bool): void {
        for (let at = item; at !== null && at !== column; at = at.parent)
            (at as Column)?.forceLayout()
        column.forceLayout()
        showWhole(item, animate)
        revealing.item = item
        revealing.animate = animate
        revealing.restart()
    }
    function showWhole(item: Item, animate: bool): void {
        const top = topOf(item)
        intoView(top, top + item.height, animate)
    }
    function followRevealed(): void {
        if (!revealing.item || !revealing.item.visible) {
            stopRevealing()
            return
        }
        showWhole(revealing.item, revealing.animate)
        revealing.restart()
    }
    function stopRevealing(): void {
        revealing.stop()
        revealing.item = null
    }
    function toTop(): void { stopRevealing(); glide.stop(); scroller.contentY = 0 }

    onTouchingChanged: if (touching) stopRevealing()

    Timer {
        id: revealing
        property Item item: null
        property bool animate: true
        interval: Tokens.revealSteadyMs
        onTriggered: revealing.item = null
    }
    Connections {
        target: column
        enabled: revealing.running
        function onImplicitHeightChanged(): void { box.followRevealed() }
    }

    Glide {
        id: glide
        flickable: scroller
    }

    Flickable {
        id: scroller
        width: box.width
        height: box.height
        contentWidth: width
        contentHeight: column.implicitHeight
        boundsBehavior: Flickable.StopAtBounds
        interactive: contentHeight > height
        clip: contentHeight > height
        onMovementStarted: {
            glide.stop()
            box.stopRevealing()
        }

        Column {
            id: column
            width: scroller.width
        }
    }

    ScrollIndicator {
        id: indicator
        flickable: scroller
    }
}
