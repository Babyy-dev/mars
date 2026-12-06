pragma ComponentBehavior: Bound
import QtQuick

Item {
    id: piece

    required property string key
    required property BarPlacesEditor editor
    readonly property var face: editor.standIns.of(key)
    readonly property bool carried: editor.carriedId === key
    readonly property Item item: real.item as Item
    readonly property bool showing: item !== null && item.visible && item.width > 0

    width: showing ? item.width : standIn.width
    height: Tokens.barHeight
    z: carried ? 3 : editor.landingId === key ? 2 : 1
    BarLayout.extraBefore: item ? item.BarLayout.extraBefore : 0
    BarLayout.fill: showing ? item.BarLayout.fill : Qt.rect(0, 0, 0, 0)
    activeFocusOnTab: true
    Accessible.role: Accessible.Button
    Accessible.name: face.name
    Keys.onLeftPressed: editor.step(key, -1)
    Keys.onRightPressed: editor.step(key, 1)

    CarryChip {
        anchors.verticalCenter: parent.verticalCenter
        width: piece.width
        height: Tokens.barModuleHeight
        frame: piece.editor.stage
        carried: piece.carried
        focused: piece.activeFocus
        onGrabbed: x => piece.editor.grab(piece.key, x, piece.x)
        onDragged: x => piece.editor.pull(x)
        onDropped: piece.editor.drop()

        Item {
            anchors.centerIn: parent
            width: piece.width
            height: piece.height
            enabled: false

            Loader {
                id: real
                anchors.verticalCenter: parent.verticalCenter
                sourceComponent: piece.editor.items.of(piece.key)
            }
            BarStandIn {
                id: standIn
                anchors.verticalCenter: parent.verticalCenter
                visible: !piece.showing
                face: piece.face
            }
        }
    }

    TipHover {
        text: piece.face.name
        muted: piece.carried
        pinned: piece.activeFocus
    }
}
