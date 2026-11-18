pragma ComponentBehavior: Bound
import QtQuick

Item {
    id: strip

    property var people: []
    property int count: 0
    property string last
    property bool unread: false
    property real maxWidth: Infinity
    signal opened()

    readonly property int facesShown: 3
    readonly property int face: 20
    readonly property int faceGap: 3
    readonly property int padX: 5
    readonly property int padY: 3
    readonly property int dot: 7
    readonly property string countWords: `${count} ${count === 1 ? "reply" : "replies"}`

    implicitWidth: line.implicitWidth + 2 * padX
    implicitHeight: line.implicitHeight + 2 * padY
    width: Math.min(implicitWidth, maxWidth)

    Tint {
        anchors.fill: parent
        radius: Tokens.small
        level: tap.pressed ? Tokens.selected : hover.hovered ? Tokens.hoverBare : 0
    }
    Row {
        id: line
        x: strip.padX
        y: strip.padY
        spacing: Tokens.controlGap
        Row {
            spacing: strip.faceGap
            Repeater {
                model: strip.people.slice(0, strip.facesShown)
                Avatar {
                    required property var modelData
                    size: strip.face
                    name: modelData.name ?? ""
                    picture: modelData.picture ?? ""
                }
            }
        }
        Txt {
            anchors.verticalCenter: parent.verticalCenter
            role: "strong"
            num: true
            size: Tokens.secondary
            color: Theme.accent
            text: strip.countWords
        }
        Txt {
            anchors.verticalCenter: parent.verticalCenter
            width: Math.min(implicitWidth, strip.maxWidth - 2 * strip.padX - x - (unreadDot.visible ? unreadDot.width + line.spacing : 0))
            visible: strip.last !== ""
            role: "caption"
            num: true
            elide: Text.ElideRight
            text: strip.last
        }
        Rectangle {
            id: unreadDot
            visible: strip.unread
            anchors.verticalCenter: parent.verticalCenter
            width: strip.dot
            height: strip.dot
            radius: strip.dot / 2
            color: Theme.accent
        }
    }
    HoverHandler {
        id: hover
        onHoveredChanged: hovered ? Tip.hover(strip, "Open the replies") : Tip.leave(strip)
    }
    TapHandler {
        id: tap
        gesturePolicy: TapHandler.ReleaseWithinBounds
        onTapped: strip.opened()
    }
}
