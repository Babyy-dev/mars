pragma ComponentBehavior: Bound
import QtQuick

Item {
    id: barGround

    required property string kind
    property bool blurred: false

    Rectangle {
        anchors.fill: parent
        visible: barGround.kind === "opaque"
        color: Theme.bg
    }

    GlassFace {
        anchors.fill: parent
        visible: barGround.kind === "glass"
        blurred: barGround.blurred
        radius: 0
        edgeAlpha: 0
        rim: 0
    }
}
