pragma ComponentBehavior: Bound
import QtQuick

Item {
    id: album

    required property var message
    required property ChatView chatView

    readonly property var photos: [message].concat(message.grid ?? [])

    implicitWidth: album.chatView.pictureWidth
    implicitHeight: grid.implicitHeight

    AlbumGrid {
        id: grid
        x: -reach
        count: album.photos.length
        across: album.chatView.pictureWidth + 2 * reach
    }
    Repeater {
        model: album.photos.slice(0, grid.shownMost)
        delegate: MessagePicture {
            required property var modelData
            required property int index
            readonly property rect spot: grid.spot(index)
            message: modelData
            chatView: album.chatView
            x: grid.x + spot.x
            y: grid.y + spot.y
            width: spot.width
            height: spot.height
            more: grid.moreOn(index)
        }
    }
}
