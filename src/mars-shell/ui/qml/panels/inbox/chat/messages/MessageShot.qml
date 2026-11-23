pragma ComponentBehavior: Bound
import QtQuick

Item {
    id: holder

    required property var message
    required property ChatView chatView

    readonly property string kind: message.kind ?? ""
    readonly property size place: chatView.pictureSize(message)

    implicitWidth: place.width
    implicitHeight: place.height + shot.above + shot.below

    MessagePicture {
        id: shot
        x: holder.kind === "sticker" ? 0 : -shot.reach
        y: shot.above
        width: holder.place.width + (holder.kind === "sticker" ? 0 : 2 * shot.reach)
        height: holder.place.height
        message: holder.message
        chatView: holder.chatView
    }
}
