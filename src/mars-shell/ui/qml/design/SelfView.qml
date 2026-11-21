pragma ComponentBehavior: Bound
import QtQuick

Item {
    id: self

    property string source
    property bool mirror: true
    property string offWords: "Camera off"
    property string tip
    readonly property real edgeAlpha: 0.22

    onTipChanged: if (tipHover.hovered) Tip.hover(self, tip)

    DarkStage {
        anchors.fill: parent
        radius: Tokens.control
        takesPresses: false
        Column {
            anchors.centerIn: parent
            visible: !feed.showing
            spacing: Tokens.roundControlCaptionGap
            Glyph {
                anchors.horizontalCenter: parent.horizontalCenter
                text: Tokens.glyphVideoOff
                color: "white"
            }
            StageLabel {
                anchors.horizontalCenter: parent.horizontalCenter
                width: Math.min(implicitWidth, self.width - 2 * Tokens.controlGap)
                role: "caption"
                quiet: true
                text: self.offWords
            }
        }
    }
    VideoFeed {
        id: feed
        anchors.fill: parent
        source: self.source
        mirror: self.mirror
        fill: true
        radius: Tokens.control
    }
    Rectangle {
        anchors.fill: parent
        radius: Tokens.control
        color: "transparent"
        border.width: 1
        border.color: Qt.rgba(1, 1, 1, self.edgeAlpha)
    }
    HoverHandler {
        id: tipHover
        onHoveredChanged: if (self.tip !== "") hovered ? Tip.hover(self, self.tip) : Tip.leave(self)
    }
}
