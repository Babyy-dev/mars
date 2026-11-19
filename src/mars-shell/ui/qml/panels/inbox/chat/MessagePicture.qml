pragma ComponentBehavior: Bound
import QtQuick

MediaShot {
    id: picture

    required property var message
    required property ChatView chatView

    readonly property string kind: message.kind ?? ""
    readonly property bool gif: !!message.gif
    readonly property bool moves: gif || !!message.animated || animatedFile

    source: kind === "video" ? message.poster ?? "" : message.media ?? ""
    thumb: message.thumb ?? ""
    loopFile: gif ? message.media ?? "" : ""
    sticker: kind === "sticker"
    playMark: kind === "video" && !gif
    moving: moves && chatView.moving && chatView.halfInSight(picture, chatView.sight)
    badge: gif ? (moving ? "" : "GIF") : kind === "video" ? message.video_badge ?? "" : ""
    progress: message.progress ?? ""
    clickable: kind !== "sticker"
    onClicked: chatView.view(message.id)

    TapHandler {
        gesturePolicy: TapHandler.ReleaseWithinBounds
        acceptedButtons: Qt.RightButton
        onTapped: (point, button) => picture.chatView.messageMenu.openAt(picture.message, null, picture,
                                                                         point.position.x, point.position.y, "")
    }
}
