pragma ComponentBehavior: Bound
import QtQuick

Item {
    id: backdrop

    required property var wallpaper
    property string output: ""
    property real zoom: 1
    readonly property alias texture: blur.texture
    readonly property real sigma: 24
    readonly property real shrink: 0.25
    readonly property real dim: 0.18

    Rectangle {
        anchors.fill: parent
        color: Theme.bg
    }
    Item {
        anchors.fill: parent
        scale: backdrop.zoom

        WallpaperPicture {
            id: picture
            anchors.fill: parent
            wallpaper: backdrop.wallpaper
            output: backdrop.output
        }
        BlurredCopy {
            id: blur
            anchors.fill: parent
            source: picture
            sigma: backdrop.sigma
            shrink: backdrop.shrink
        }
        Rectangle {
            anchors.fill: parent
            color: Qt.rgba(0, 0, 0, backdrop.dim)
        }
    }
}
