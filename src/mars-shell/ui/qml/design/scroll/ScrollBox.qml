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
        column.forceLayout()
        const top = topOf(item)
        intoView(top, top + item.height, animate)
    }
    function toTop(): void { glide.stop(); scroller.contentY = 0 }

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
        onMovementStarted: glide.stop()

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
