pragma ComponentBehavior: Bound
import QtQuick

Item {
    id: button

    property string glyph
    property string text
    property bool accent: false
    property int count: 0
    property string tip
    signal clicked()

    readonly property real side: 38
    readonly property real groundMix: 0.16
    readonly property real hoverMix: 0.22
    readonly property real edgeAlpha: 0.10
    readonly property real glyphSize: 22
    readonly property real textSize: 16
    readonly property real countOut: 6

    implicitWidth: side
    implicitHeight: side

    Shadow {
        card: ground
        radius: ground.radius
        layers: Tokens.shadowMenu
        room: Tokens.shadowMenuRoom
    }
    Rectangle {
        id: ground
        anchors.fill: parent
        radius: width / 2
        color: Theme.mix(Theme.bg, Theme.fg, hover.hovered ? button.hoverMix : button.groundMix)
        border.width: 1
        border.color: Theme.alpha(Theme.fg, button.edgeAlpha)
        Behavior on color { ColorAnimation { duration: Tokens.stateMs } }
    }
    Glyph {
        anchors.centerIn: parent
        visible: button.glyph !== ""
        text: button.glyph
        color: Theme.fg
        font.pixelSize: button.glyphSize
    }
    Txt {
        anchors.centerIn: parent
        visible: button.text !== ""
        text: button.text
        color: button.accent ? Theme.accent : Theme.fg
        size: button.textSize
        font.weight: Font.Bold
    }
    Count {
        visible: button.count > 0
        x: button.width - width + button.countOut
        y: -button.countOut
        value: button.count
        accent: true
    }
    HoverHandler {
        id: hover
        cursorShape: Qt.PointingHandCursor
        onHoveredChanged: hovered && button.tip !== "" ? Tip.hover(button, button.tip) : Tip.leave(button)
    }
    TapHandler {
        gesturePolicy: TapHandler.ReleaseWithinBounds
        onTapped: button.clicked()
    }
}
