pragma ComponentBehavior: Bound
import QtQuick

Item {
    id: scrollList

    property alias model: list.model
    property alias delegate: list.delegate
    property alias header: list.header
    property alias footer: list.footer
    property alias spacing: list.spacing
    property alias indent: list.leftMargin
    property alias reuseItems: list.reuseItems
    readonly property alias contentHeight: list.contentHeight
    readonly property real indicatorRoom: indicator.room

    function toTop(): void {
        list.positionViewAtBeginning()
        list.contentY = list.originY
    }

    function itemAt(index: int): Item { return list.itemAtIndex(index) }

    function reveal(index: int): void { list.positionViewAtIndex(index, ListView.Contain) }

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
        }
    }

    ScrollIndicator {
        id: indicator
        flickable: list
    }
}
