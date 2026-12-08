pragma ComponentBehavior: Bound
import QtQuick

Item {
    id: barGround

    required property real shownX
    required property real shownWidth
    required property real faceY
    required property real faceHeight
    required property real boxX
    required property real boxWidth
    required property real corner
    required property real edge
    required property real ground
    required property bool blurred
    property Item behind: null
    property rect seen
    property var look: null
    readonly property bool plain: corner === 0 && ground === 1

    x: shownX
    y: faceY
    width: shownWidth
    height: faceHeight

    Loader {
        anchors.fill: parent
        active: barGround.behind !== null && barGround.ground < 1
        clip: true
        sourceComponent: Item {
            BackdropStandIn {
                x: barGround.boxX
                width: barGround.boxWidth
                height: barGround.height
                behind: barGround.behind
                seen: barGround.seen
                corner: barGround.corner
                look: barGround.look
                ground: barGround.ground
            }
        }
    }

    GlassFace {
        id: glass
        anchors.fill: parent
        visible: !barGround.plain
        boxX: barGround.boxX
        boxWidth: barGround.boxWidth
        radius: barGround.corner
        ground: barGround.ground
        blurred: barGround.blurred
        edgeAlpha: barGround.edge * glass.materialEdgeAlpha
        rim: barGround.edge * glass.materialRim
    }

    Rectangle {
        anchors.fill: parent
        visible: barGround.plain
        color: Theme.bg
    }
}
