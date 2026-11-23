pragma ComponentBehavior: Bound
import QtQuick

Item {
    id: morph

    required property real at
    required property bool moving
    property rect first
    property rect second
    default property alias content: holder.data
    readonly property real drawnWidth: first.width + (second.width - first.width) * at
    readonly property real bodyWidth: moving ? Math.max(first.width, second.width) : at < 0.5 ? first.width : second.width
    readonly property real bodyHeight: moving ? Math.max(first.height, second.height) : at < 0.5 ? first.height : second.height

    x: first.x + (second.x - first.x) * at
    y: first.y + (second.y - first.y) * at
    width: bodyWidth
    height: bodyHeight
    transformOrigin: Item.TopLeft
    scale: bodyWidth > 0 ? drawnWidth / bodyWidth : 1
    layer.enabled: moving
    layer.smooth: true

    Item {
        id: holder
        anchors.fill: parent
    }
}
