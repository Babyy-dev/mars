pragma ComponentBehavior: Bound
import QtQuick

Item {
    id: picture

    required property var file
    property int size: Tokens.pickerLead
    property bool large: false
    readonly property url source: Shell.fileUrl(file.thumb ? file.thumb : file.image ? file.path : "")
    readonly property bool shown: image.status === Image.Ready

    implicitWidth: size
    implicitHeight: size

    Image {
        id: image
        anchors.fill: parent
        visible: picture.shown
        source: picture.source
        asynchronous: true
        cache: false
        fillMode: picture.large ? Image.PreserveAspectFit : Image.PreserveAspectCrop
        sourceSize: Qt.size(Math.ceil(picture.size * Shell.devicePixelRatio(picture)),
                            Math.ceil(picture.size * Shell.devicePixelRatio(picture)))
    }
    Glyph {
        anchors.fill: parent
        visible: !picture.shown
        text: picture.file.broken ? Tokens.glyphFileBroken : Tokens.fileGlyph(picture.file.kind ?? "")
        font.pixelSize: picture.size
        color: picture.file.kind === "folder" ? Theme.accent : Theme.alpha(Theme.fg, Tokens.glyphAlpha)
    }
}
