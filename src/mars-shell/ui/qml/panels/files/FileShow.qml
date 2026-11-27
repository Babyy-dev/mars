pragma ComponentBehavior: Bound
import QtQuick

Item {
    id: show

    required property FileLook looked
    required property var file
    required property int size
    property real pictureRatio: 1
    property bool quick: false
    property bool live: true
    readonly property bool here: file !== null && looked.path !== "" && looked.path === (file?.path ?? "")
    readonly property string peek: here ? looked.peek : ""
    readonly property string played: here && live && looked.plays ? looked.source : ""

    implicitWidth: size
    implicitHeight: played !== "" ? media.implicitHeight : peek !== "" ? text.implicitHeight : picture.height

    onPlayedChanged: {
        media.source = ""
        if (played !== "")
            media.setSource(Qt.resolvedUrl("MediaLook.qml"), { path: played, file: show.file, size: show.size, autoplay: show.quick })
    }

    FilePicture {
        id: picture
        anchors.horizontalCenter: parent.horizontalCenter
        width: show.size * Math.min(1, show.pictureRatio)
        height: show.size / Math.max(1, show.pictureRatio)
        visible: show.played === "" && show.peek === ""
        size: show.size
        large: true
        heldSize: show.quick ? Tokens.pickerPreviewPicture : 0
        shared: !show.quick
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
