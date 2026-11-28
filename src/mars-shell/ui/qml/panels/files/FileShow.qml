pragma ComponentBehavior: Bound
import QtQuick

Item {
    id: show

    required property FileLook looked
    required property var file
    required property int size
    property real pictureRatio: 1
    property list<var> nearby: []
    property bool quick: false
    property bool live: true
    readonly property bool here: file !== null && looked.path !== "" && looked.path === (file?.path ?? "")
    readonly property string peek: here ? looked.peek : ""
    readonly property alias shownPicture: picture
    readonly property string played: here && live && looked.plays ? looked.source : ""

    implicitWidth: size
    implicitHeight: played !== "" ? media.implicitHeight : peek !== "" ? text.implicitHeight : picture.height

    onPlayedChanged: {
        media.source = ""
        if (played !== "")
            media.setSource(Qt.resolvedUrl("MediaLook.qml"), { path: played, file: show.file, size: show.size, autoplay: show.quick })
    }

    MouseArea {
        id: keepsOpenOnClick
        anchors.fill: picture
        enabled: show.quick
        visible: picture.visible
        acceptedButtons: Qt.AllButtons
    }
    ZoomablePicture {
        id: picture
        anchors.horizontalCenter: parent.horizontalCenter
        width: show.size * Math.min(1, show.pictureRatio)
        height: show.size / Math.max(1, show.pictureRatio)
        enabled: show.quick
        ownsWheel: true
        visible: show.played === "" && show.peek === ""
        size: show.size
        depth: picture.zoom > 1 ? Tokens.viewerDeepest : 1
        nearby: show.live && !show.looked.packed ? show.nearby : []
        marksMissing: true
        file: show.looked.pictured(show.file) ?? ({})
    }
    Txt {
        id: text
        width: show.width
        visible: show.played === "" && show.peek !== ""
        mono: true
        role: "sub"
        wrapMode: Text.WrapAnywhere
        maximumLineCount: Tokens.pickerPeekLines
        elide: Text.ElideRight
        text: show.peek
    }
    Loader {
        id: media
        width: show.width
        visible: show.played !== ""
    }
}
