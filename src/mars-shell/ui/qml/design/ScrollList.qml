pragma ComponentBehavior: Bound
import QtQuick

Item {
    id: scrollList

    property alias model: list.model

    function toTop(): void {
        glide.stop()
        list.positionViewAtBeginning()
        list.contentY = list.originY
    }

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
            cacheBuffer: scrollList.height
            onMovementStarted: glide.stop()
        }
    }

    ScrollIndicator { flickable: list }
}
