pragma ComponentBehavior: Bound
import QtQuick

Rectangle {
    id: badge
    property string glyph
    property bool on: false
    property bool alert: false
    property bool attention: false
    property bool small: false
    property bool large: false
    property bool clickable: false
    property string tint: ""
    property int side: small ? 18 : large ? Tokens.badgeLarge : 28
    property string label
    property string tip
    readonly property real tintAlpha: 0.16
    signal clicked()
    signal secondaryClicked()

    onTipChanged: if (hover.hovered && tip !== "") Tip.hover(badge, tip)

    width: side
    height: width
    radius: width / 2
    border.width: small ? 2 : 0
    border.color: Theme.bg
    color: tint !== "" ? Theme.alpha(Theme.role(tint), tintAlpha)
         : on ? (hover.hovered && clickable ? Theme.shade(Theme.accent, 1.08) : Theme.accent)
         : alert ? Theme.red : attention ? Theme.orange
         : Theme.alpha(Theme.fg, Tokens.badgeAlpha + (hover.hovered && clickable ? Tokens.hover : 0))
    Behavior on color { ColorAnimation { duration: Tokens.stateMs } }

    Glyph {
        anchors.centerIn: parent
        visible: badge.label === ""
        text: badge.glyph
        font.pixelSize: badge.small ? 11 : badge.large ? Tokens.display : 15
        color: badge.tint !== "" ? Theme.role(badge.tint) : badge.large ? Theme.fg : badge.on || badge.alert || badge.attention ? Theme.bg : Theme.alpha(Theme.fg, 0.85)
        Behavior on color { ColorAnimation { duration: Tokens.stateMs } }
    }
    Txt {
        anchors.centerIn: parent
        visible: badge.label !== ""
        text: badge.label
        role: "strong"
        size: Tokens.secondary
        color: badge.on ? Theme.bg : Theme.alpha(Theme.fg, 0.85)
    }
    HoverHandler {
        id: hover
        enabled: badge.clickable
        cursorShape: Qt.PointingHandCursor
        onHoveredChanged: if (badge.tip !== "") hovered ? Tip.hover(badge, badge.tip) : Tip.leave(badge)
    }
    TapHandler { gesturePolicy: TapHandler.ReleaseWithinBounds; enabled: badge.clickable; onTapped: badge.clicked() }
    TapHandler { gesturePolicy: TapHandler.ReleaseWithinBounds; enabled: badge.clickable; acceptedButtons: Qt.RightButton; onTapped: badge.secondaryClicked() }
}
