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
    readonly property bool plain: corner === 0 && ground === 1

    x: shownX
    y: faceY
    width: shownWidth
    height: faceHeight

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
