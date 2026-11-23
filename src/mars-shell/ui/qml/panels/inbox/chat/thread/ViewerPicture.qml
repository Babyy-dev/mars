pragma ComponentBehavior: Bound
import QtQuick

Zoomable {
    id: picture

    required property var message
    property bool playing: false
    property bool live: false

    readonly property string messageId: message.id ?? ""
    readonly property MessageMedia media: MessageMedia { message: picture.message }
    readonly property bool loops: media.film && !!message.gif
    readonly property string file: media.file
    readonly property string stand: media.still
    readonly property bool animatedFile: /\.gif$/i.test(file)
    readonly property size clipFitted: clipFeed.showing ? fittedInside(clipFeed.frameSize) : Qt.size(0, 0)

    function fittedInside(frame: size): size {
        const scale = Math.min(clipFeed.width / frame.width, clipFeed.height / frame.height)
        return Qt.size(frame.width * scale, frame.height * scale)
    }

    fitted: clipFeed.showing ? clipFitted
                             : animatedFile ? Qt.size(moving.paintedWidth, moving.paintedHeight)
                                            : Qt.size(image.paintedWidth, image.paintedHeight)
    onMessageIdChanged: fit()

    Image {
        id: image
        anchors.fill: parent
        visible: picture.stand !== "" && !picture.animatedFile && !clipFeed.showing
                 && !(picture.media.film && picture.playing)
        source: picture.stand !== "" && !picture.animatedFile ? "file://" + picture.stand : ""
        fillMode: Image.PreserveAspectFit
        asynchronous: true
        smooth: true
        mipmap: true
        sourceSize: picture.file !== "" ? Qt.size(Math.ceil(picture.width * Tokens.viewerDeepest), Math.ceil(picture.height * Tokens.viewerDeepest)) : undefined
    }
    AnimatedImage {
        id: moving
        anchors.fill: parent
        source: picture.animatedFile ? "file://" + picture.file : ""
        playing: picture.live
        fillMode: Image.PreserveAspectFit
        asynchronous: true
        smooth: true
    }
    VideoFeed {
        id: clipFeed
        anchors.fill: parent
        source: picture.live && picture.loops ? picture.message.media ?? "" : ""
    }
}
