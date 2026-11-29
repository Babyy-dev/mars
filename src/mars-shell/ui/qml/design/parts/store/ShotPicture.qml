pragma ComponentBehavior: Bound
import QtQuick

Item {
    id: shotPicture

    property string path
    property string blurhash
    readonly property bool arrived: arrival.value >= 1

    RoundImage {
        anchors.fill: parent
        radius: Tokens.inner
        asynchronous: false
        visible: arrival.value < 1
        source: shotPicture.blurhash !== "" ? "image://blurhash/" + encodeURIComponent(shotPicture.blurhash) : ""
    }

    RoundImage {
        id: picture
        anchors.fill: parent
        radius: Tokens.inner
        opacity: arrival.value
        source: shotPicture.path !== "" ? "file://" + shotPicture.path : ""
    }

    Spring {
        id: arrival
        feel: Feels.fade
        target: picture.status === Image.Ready ? 1 : 0
    }
}
