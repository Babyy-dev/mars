pragma ComponentBehavior: Bound
import QtQuick

Item {
    id: picture

    required property var file
    property int size: Tokens.pickerLead
    property bool large: false
    property list<var> nearby: []
    property bool shared: false
    property real depth: 1
    property bool plays: true
    property bool marksMissing: true
    property Image front: null
    readonly property bool wholeFile: file.image === true && (large || !file.thumb)
    readonly property url source: sourceOf(file)
    readonly property bool drawn: front !== null && front.implicitWidth > 0
    readonly property bool shown: front?.status === Image.Ready
    readonly property bool expected: source.toString() !== "" && front?.status !== Image.Error
    readonly property bool moving: large && file.animated === true && shown
    readonly property real pixels: Shell.devicePixelRatio(picture)
    readonly property AnimatedImage playingImage: motion.item as AnimatedImage
    readonly property size painted: playingImage?.status === Image.Ready ? Qt.size(playingImage.paintedWidth, playingImage.paintedHeight)
                                  : drawn ? Qt.size(front.paintedWidth, front.paintedHeight)
                                  : Qt.size(0, 0)

    implicitWidth: size
    implicitHeight: size

    function sourceOf(row: var): url {
        const drawing = row.image === true && (large || !row.thumb) ? row.path : row.thumb ?? ""
        return drawing === "" ? "" : `${Shell.fileUrl(drawing)}?modified=${row.modified ?? ""}`
    }
    function slotted(): list<Image> {
        const all = []
        for (let at = 0; at < slots.count; at++)
            all.push(slots.itemAt(at) as Image)
        return all.filter(slot => slot !== null)
    }
    function holding(drawing: string, wanted: list<string>, all: list<Image>): Image {
        const kept = all.find(slot => slot.source.toString() === drawing)
        if (kept)
            return kept
        const free = all.find(slot => !wanted.includes(slot.source.toString()))
        free.source = ""
        free.source = drawing
        return free
    }
    function bringForward(): void {
        const all = slotted()
        const current = source.toString()
        front = current === "" || all.length === 0 ? null : holding(current, [current], all)
        keepAhead()
    }
    function keepAhead(): void {
        const all = slotted()
        const current = source.toString()
        const ahead = shown ? nearby.map(row => sourceOf(row).toString()).filter(drawing => drawing !== "" && drawing !== current) : []
        const wanted = [current, ...ahead.slice(0, all.length - 1)]
        wanted.slice(1).forEach(drawing => holding(drawing, wanted, all))
        all.filter(slot => slot.status === Image.Loading && !wanted.includes(slot.source.toString()))
           .forEach(slot => slot.source = "")
    }

    onSourceChanged: bringForward()
    onNearbyChanged: keepAhead()
    onShownChanged: keepAhead()

    Repeater {
        id: slots
        model: picture.large ? 3 : 1
        onItemAdded: picture.bringForward()

        Image {
            id: slot
            readonly property bool inFront: slot === picture.front
            anchors.fill: parent
            visible: inFront && implicitWidth > 0 && picture.playingImage?.status !== Image.Ready
            asynchronous: true
            retainWhileLoading: true
            cache: picture.shared || !picture.large
            mipmap: inFront && picture.depth > 1
            fillMode: picture.large ? Image.PreserveAspectFit : Image.PreserveAspectCrop
            sourceSize: Qt.size(Math.ceil(picture.size * (inFront ? picture.depth : 1) * picture.pixels),
                                Math.ceil(picture.size * (inFront ? picture.depth : 1) * picture.pixels))
        }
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
            playing: picture.plays && picture.OnScreen.shown
        }
    }
    Glyph {
        anchors.fill: parent
        visible: picture.marksMissing && !picture.expected
        text: picture.file.broken ? Tokens.glyphFileBroken
              : picture.file.special ? Tokens.folderGlyph(picture.file.special)
              : Tokens.fileGlyph(picture.file.kind ?? "")
        font.pixelSize: picture.size
        color: picture.file.kind === "folder" ? Theme.accent : Theme.alpha(Theme.fg, Tokens.glyphAlpha)
    }
}
