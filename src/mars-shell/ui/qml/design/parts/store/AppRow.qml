pragma ComponentBehavior: Bound
import QtQuick

Nudge {
    id: appRow

    required property var row
    property string line: row.summary ?? ""
    property bool selected: false
    property bool held: false
    signal aimed(Item source, list<Item> parts, real corner, string id)
    signal picked(Item source, list<Item> parts, real corner, string id)
    signal installAsked(string id)
    signal menuAsked(real x, real y)
    readonly property list<Item> parts: [lockup.iconItem, lockup.nameItem, lockup.summaryItem, button]
    readonly property string appId: row.id

    function aim(): void {
        aimed(appRow, parts, ground.radius, row.id)
    }
    function pick(): void {
        picked(appRow, parts, ground.radius, row.id)
    }

    onAppIdChanged: {
        settle()
        button.settle()
    }

    pressed: tap.pressed
    implicitHeight: Math.max(lockup.implicitHeight, button.implicitHeight) + 2 * Tokens.storeRowPad
    activeFocusOnTab: true
    Keys.onPressed: event => {
        if (ListKeys.activates(event)) {
            event.accepted = true
            appRow.pick()
        } else if (ListKeys.asksMenu(event)) {
            event.accepted = true
            appRow.menuAsked(Tokens.pad, appRow.height)
        }
    }
    Accessible.role: Accessible.Button
    Accessible.name: row.name
    Accessible.onPressAction: appRow.pick()

    Tint {
        id: ground
        width: appRow.width
        height: appRow.height
        Concentric.minimum: Tokens.control
        radius: Concentric.largest
        level: hover.hovered ? Tokens.hover : 0
        firm: tap.pressed || appRow.selected || appRow.held ? Tokens.selected : 0
    }

    AppLockup {
        id: lockup
        x: Tokens.storeRowPad
        width: (button.visible ? button.x - Tokens.storeLockupGap : appRow.width - Tokens.storeRowPad) - x
        anchors.verticalCenter: parent.verticalCenter
        icon: appRow.row.icon ?? ""
        glyph: appRow.row.glyph ?? ""
        name: appRow.row.name
        summary: button.note !== "" ? button.note : appRow.line
        summaryError: button.failure !== ""
    }

    AppButton {
        id: button
        x: appRow.width - width - Tokens.storeRowPad
        anchors.verticalCenter: parent.verticalCenter
        row: appRow.row
        onInstallAsked: id => appRow.installAsked(id)
    }

    TipHover { id: hover; parent: appRow.hits }
    TapHandler {
        id: tap
        parent: appRow.hits
        gesturePolicy: TapHandler.ReleaseWithinBounds
        onPressedChanged: if (pressed) appRow.aim()
        onTapped: appRow.pick()
    }
    SecondaryTap {
        parent: appRow.hits
        onAsked: (x, y) => appRow.menuAsked(x, y)
    }

    FocusRing {
        visible: appRow.activeFocus
        around: ground
        cornerRadius: ground.radius
    }
}
