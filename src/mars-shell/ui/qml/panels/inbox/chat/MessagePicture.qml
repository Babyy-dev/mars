pragma ComponentBehavior: Bound
import QtQuick

MediaShot {
    id: picture

    required property var message
    required property ChatView chatView

    readonly property string kind: message.kind ?? ""
    readonly property bool gif: !!message.gif
    readonly property string videoBadge: [message.video_seconds ? Format.clock(message.video_seconds) : "",
                                          message.video_size ? Format.bytes(message.video_size) : ""].filter(part => part !== "").join(" · ")
    readonly property bool moves: gif || !!message.animated || animatedFile

    source: kind === "video" ? message.poster ?? "" : message.media ?? ""
    thumb: message.thumb ?? ""
    loopFile: gif ? message.media ?? "" : ""
    sticker: kind === "sticker"
    playMark: kind === "video" && !gif
    moving: moves && chatView.moving && chatView.halfInSight(picture, chatView.sight)
    badge: gif ? (moving ? "" : "GIF") : kind === "video" ? videoBadge : ""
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
