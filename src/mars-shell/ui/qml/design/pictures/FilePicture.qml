pragma ComponentBehavior: Bound
import QtQuick

Item {
    id: picture

    required property var file
    property int size: Tokens.pickerLead
    property bool large: false
    property int heldSize: 0
    property bool shared: false
    readonly property bool wholeFile: file.image === true && (large || !file.thumb)
    readonly property string drawnPath: wholeFile ? file.path : file.thumb ?? ""
    readonly property url source: drawnPath === "" ? "" : `${Shell.fileUrl(drawnPath)}?modified=${file.modified ?? ""}`
    readonly property bool shown: image.status === Image.Ready
    readonly property bool expected: source.toString() !== "" && image.status !== Image.Error
    readonly property bool moving: large && file.animated === true && shown
    readonly property real pixels: Shell.devicePixelRatio(picture)

    implicitWidth: size
    implicitHeight: size

    Image {
        anchors.fill: parent
        visible: picture.heldSize > 0 && !picture.shown && status === Image.Ready
        source: picture.heldSize > 0 && !picture.shown ? picture.source : ""
        asynchronous: true
        cache: true
        fillMode: image.fillMode
        sourceSize: Qt.size(Math.ceil(picture.heldSize * picture.pixels), Math.ceil(picture.heldSize * picture.pixels))
    }
    Image {
        id: image
        anchors.fill: parent
        visible: picture.shown && (motion.item as AnimatedImage)?.status !== Image.Ready
        source: picture.source
        asynchronous: true
        cache: picture.shared || !picture.large
        fillMode: picture.large ? Image.PreserveAspectFit : Image.PreserveAspectCrop
        sourceSize: Qt.size(Math.ceil(picture.size * picture.pixels), Math.ceil(picture.size * picture.pixels))
    }
    Loader {
        id: motion
        anchors.fill: parent
        active: picture.moving
        sourceComponent: AnimatedImage {
            source: picture.source
            asynchronous: true
            cache: false
            fillMode: Image.PreserveAspectFit
            playing: picture.OnScreen.shown
        }
    }
    Glyph {
        anchors.fill: parent
        visible: !picture.expected
        text: picture.file.broken ? Tokens.glyphFileBroken
              : picture.file.special ? Tokens.folderGlyph(picture.file.special)
              : Tokens.fileGlyph(picture.file.kind ?? "")
        font.pixelSize: picture.size
        color: picture.file.kind === "folder" ? Theme.accent : Theme.alpha(Theme.fg, Tokens.glyphAlpha)
    }
}
