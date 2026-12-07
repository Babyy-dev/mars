pragma ComponentBehavior: Bound
import QtQuick

RoundedLayer {
    id: sample

    required property var wallpaper
    readonly property Item picture: photo

    radius: Tokens.control
    color: "transparent"

    RecolouredPicture {
        id: photo
        anchors.fill: parent
        source: Tokens.wallpaperUrl(sample.wallpaper)
        radius: 0
        shared: true
    }
}
