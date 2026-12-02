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
    function intoView(y0: real, y1: real, animate: bool): void {
        const top = glide.running ? glide.destination : scroller.contentY
        const bottom = top + scroller.height
        if (y0 < top)
            glide.to(y0, animate)
        else if (y1 > bottom)
            glide.to(Math.min(y0, y1 - scroller.height), animate)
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
