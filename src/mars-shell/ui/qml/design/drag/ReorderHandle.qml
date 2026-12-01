pragma ComponentBehavior: Bound
import QtQuick

Item {
    id: handle

    required property Reorder order
    required property Item row
    required property int index
    required property int count
    property var spans: null
    property real corner: Tokens.control
    property string tip: "Drag to reorder"
    readonly property bool held: order.held(index)

    objectName: `reorder.${index}`
    implicitWidth: Tokens.reorderHandle
    implicitHeight: Tokens.reorderHandle
    visible: count > 1

    Binding {
        target: handle.row
        property: "z"
        value: handle.order.from === handle.index ? 1 : 0
    }

    Spring {
        id: lift
        feel: Feels.fade
        target: handle.held ? 1 : 0
    }

    Item {
        parent: handle.row
        z: -1
        width: handle.row.width
        height: handle.row.height
        opacity: lift.value
        visible: opacity > 0
        Shadow {
            card: face
            radius: handle.corner
            layers: Tokens.shadowPacked
            room: Tokens.shadowPackedRoom
        }
        RoundedBox {
            id: face
            anchors.fill: parent
            radius: handle.corner
            color: Theme.mix(Theme.bg, Theme.fg, Tokens.hover)
            border.width: 1
            border.color: Theme.alpha(Theme.fg, Tokens.divider)
        }
    }

    Tint {
        anchors.fill: parent
        radius: Tokens.small
        level: grip.containsMouse ? Tokens.hoverBare : 0
        firm: grip.pressed ? Tokens.selected : 0
    }
    Glyph {
        anchors.fill: parent
        text: Tokens.glyphGrip
        color: Theme.alpha(Theme.fg, grip.containsMouse || handle.held ? Tokens.secondaryAlpha : Tokens.tertiaryAlpha)
    }
    ReorderGrip {
        id: grip
        anchors.fill: parent
        hoverEnabled: true
        order: handle.order
        row: handle.row
        index: handle.index
        count: handle.count
        spans: handle.spans
    }
    TipHover { text: handle.tip; muted: grip.pressed }
}
