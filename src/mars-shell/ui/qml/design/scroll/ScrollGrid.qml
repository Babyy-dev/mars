pragma ComponentBehavior: Bound
import QtQuick

Item {
    id: scrollGrid

    property alias model: grid.model
    property alias delegate: grid.delegate
    property alias cellWidth: grid.cellWidth
    property alias cellHeight: grid.cellHeight
    readonly property int across: Math.max(1, Math.floor(grid.width / grid.cellWidth))

    function itemAt(index: int): Item { return grid.itemAtIndex(index) }

    function reveal(index: int): void {
        const row = Math.floor(index / across)
        glide.intoView(row * grid.cellHeight, (row + 1) * grid.cellHeight, true)
    }

    Glide {
        id: glide
        flickable: grid
    }

    Elastic {
        anchors.fill: parent
        flickable: grid
        GridView {
            id: grid
            width: scrollGrid.width
            height: scrollGrid.height
            clip: true
            boundsBehavior: Flickable.StopAtBounds
            keyNavigationEnabled: false
            cacheBuffer: Math.max(0, scrollGrid.height)
            onMovementStarted: glide.stop()
        }
    }

    ScrollIndicator { flickable: grid }
}
