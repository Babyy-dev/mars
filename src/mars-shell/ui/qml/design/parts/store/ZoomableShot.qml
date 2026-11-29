pragma ComponentBehavior: Bound
import QtQuick

ZoomablePicture {
    id: zoomableShot

    required property var shot
    property string shotPath
    readonly property bool arrived: pictureFitted.width > 0
    readonly property real standInScale: shot.w > 0 && shot.h > 0
                                         ? Math.min((width - 2 * gutter) / shot.w, height / shot.h) : 0
    readonly property size standInFitted: standInScale > 0 ? Qt.size(shot.w * standInScale, shot.h * standInScale) : Qt.size(0, 0)

    file: ({ path: shotPath, image: true })
    shared: true
    fitted: arrived ? pictureFitted : standInFitted

    ShotPicture {
        id: standIn
        anchors.centerIn: parent
        width: zoomableShot.standInFitted.width
        height: zoomableShot.standInFitted.height
        radius: 0
        visible: !zoomableShot.arrived || standIn.landing
        path: zoomableShot.shotPath
        blurhash: zoomableShot.shot.blurhash ?? ""
    }
}
