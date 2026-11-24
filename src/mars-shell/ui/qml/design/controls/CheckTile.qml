pragma ComponentBehavior: Bound
import QtQuick

Item {
    id: tile

    property bool chosen: false
    default property alias content: body.data
    signal toggled()

    readonly property int pad: Tokens.gap

    implicitHeight: Math.max(check.implicitHeight, body.childrenRect.height) + 2 * pad
    activeFocusOnTab: true
    Accessible.role: Accessible.CheckBox
    Accessible.checkable: true
    Accessible.checked: tile.chosen
    Accessible.onToggleAction: tile.toggled()
    Accessible.onPressAction: tile.toggled()
    Keys.onPressed: event => {
        if (ListKeys.activates(event)) {
            event.accepted = true
            tile.toggled()
        }
    }

    Tint {
        id: face
        anchors.fill: parent
        radius: Tokens.control
        level: hover.hovered ? Tokens.hoverBare : 0
        firm: tap.pressed || tile.chosen ? Tokens.selected : 0
    }
    FocusRing {
        around: face
        cornerRadius: Tokens.control
        visible: tile.activeFocus
    }
    RoundCheck {
        id: check
        x: tile.pad
        anchors.verticalCenter: parent.verticalCenter
        chosen: tile.chosen
    }
    Item {
        id: body
        x: check.x + check.width + Tokens.gap
        y: tile.pad
        width: tile.width - x - tile.pad
        height: tile.height - 2 * tile.pad
    }
    HoverHandler { id: hover }
    TapHandler {
        id: tap
        gesturePolicy: TapHandler.ReleaseWithinBounds
        onTapped: tile.toggled()
    }
}
