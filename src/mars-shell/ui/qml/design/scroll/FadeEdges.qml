pragma ComponentBehavior: Bound
import QtQuick

Item {
    id: edges

    property real fade: 0
    property real hold: 0
    default property alias content: holder.data

    Item {
        id: holder
        anchors.fill: parent
        layer.enabled: edges.fade > 0
        PixelSnap.active: layer.enabled
        layer.effect: ShaderEffect {
            property real span: edges.height
            property real fade: edges.fade
            property real hold: edges.hold
            fragmentShader: "qrc:/shaders/fadeedges.frag.qsb"
        }
    }
}
