pragma ComponentBehavior: Bound
import QtQuick

Item {
    id: scrollList

    property alias model: list.model
    property alias delegate: list.delegate
    property alias header: list.header
    property alias footer: list.footer
    readonly property alias contentHeight: list.contentHeight

    function toTop(): void {
        glide.stop()
        list.positionViewAtBeginning()
        list.contentY = list.originY
    }

    function itemAt(index: int): Item { return list.itemAtIndex(index) }

    function reveal(index: int): void {
        const row = list.itemAtIndex(index)
        if (row)
            glide.intoView(row.y, row.y + row.height, true)
        else
            list.positionViewAtIndex(index, ListView.Contain)
    }

    Glide {
        id: glide
        flickable: list
    }

    Elastic {
        anchors.fill: parent
        flickable: list
        ListView {
            id: list
            width: scrollList.width
            height: scrollList.height
            clip: true
            boundsBehavior: Flickable.StopAtBounds
            keyNavigationEnabled: false
            cacheBuffer: Math.max(0, scrollList.height)
            onMovementStarted: glide.stop()
        }
    }

    ScrollIndicator { flickable: list }
}
