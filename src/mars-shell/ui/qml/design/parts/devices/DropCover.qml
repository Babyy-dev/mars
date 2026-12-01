pragma ComponentBehavior: Bound
import QtQuick

Item {
    id: cover

    property bool live: false
    property string name
    readonly property bool hot: target.containsDrag
    signal dropped(DragEvent drop)

    visible: live

    RoundedBox {
        anchors.fill: parent
        Concentric.minimum: Tokens.control
        color: Theme.alpha(Theme.accent, cover.hot ? Tokens.dropTintHot : Tokens.dropTint)
        border.width: Tokens.dropEdge
        border.color: Theme.alpha(Theme.accent, Tokens.dropEdgeAlpha)
        Behavior on color { ColorAnimation { duration: Tokens.stateMs } }
    }
    RoundedBox {
        anchors.centerIn: parent
        width: Math.min(cover.width, words.implicitWidth + 2 * Tokens.dropPillPadX)
        height: words.implicitHeight + 2 * Tokens.dropPillPadY
        radius: height / 2
        color: cover.hot ? Theme.accent : Theme.alpha(Theme.bg, Tokens.stickyAlpha)
        Txt {
            id: words
            anchors.centerIn: parent
            width: Math.min(implicitWidth, cover.width - 2 * Tokens.dropPillPadX)
            elide: Text.ElideRight
            role: "strong"
            color: cover.hot ? Theme.bg : Theme.fg
            text: cover.hot ? `Drop to send to ${cover.name}` : cover.name
        }
    }
    DropArea {
        id: target
        anchors.fill: parent
        enabled: cover.live
        onDropped: drop => cover.dropped(drop)
    }
}
