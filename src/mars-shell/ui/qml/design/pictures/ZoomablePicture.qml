pragma ComponentBehavior: Bound
import QtQuick

Zoomable {
    id: zoomable

    required property var file
    property bool live: true
    property alias size: picture.size
    property alias depth: picture.depth
    property alias nearby: picture.nearby
    property alias shared: picture.shared
    property alias marksMissing: picture.marksMissing
    property alias drawsPicture: picture.visible
    readonly property alias pictureFitted: picture.painted
    readonly property string path: file?.path ?? ""

    fitted: pictureFitted
    onPathChanged: fit()

    FilePicture {
        id: picture
        anchors.fill: parent
        file: zoomable.file
        size: Math.max(zoomable.width, zoomable.height)
        large: true
        depth: Tokens.viewerDeepest
        plays: zoomable.live
        marksMissing: false
    }
}
