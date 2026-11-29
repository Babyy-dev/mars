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
    readonly property string blurhash: shot.blurhash ?? ""

    file: ({ path: shotPath, image: true })
    shared: true
    fitted: arrived ? pictureFitted : standInFitted
    onArrivedChanged: if (!arrived) arrival.jump(0)

    Image {
        anchors.centerIn: parent
        width: zoomableShot.standInFitted.width
        height: zoomableShot.standInFitted.height
        asynchronous: false
        smooth: true
        opacity: 1 - arrival.value
        visible: opacity > 0
        source: zoomableShot.blurhash !== "" ? "image://blurhash/" + encodeURIComponent(zoomableShot.blurhash) : ""
    }

    Spring {
        id: arrival
        feel: Feels.fade
        target: zoomableShot.arrived ? 1 : 0
    }
}
