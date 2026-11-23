pragma ComponentBehavior: Bound
import QtQuick

Item {
    id: lift

    default property alias content: holder.data
    property real sigma: 10
    property real drop: 2
    property real depth: 0.5
    readonly property real room: Math.ceil(sigma * 3)
    readonly property color ink: "black"

    implicitWidth: holder.childrenRect.width
    implicitHeight: holder.childrenRect.height

    ShaderEffectSource {
        id: shape
        sourceItem: canvas
        hideSource: false
        visible: false
    }

    ShaderEffect {
        id: inked
        width: canvas.width
        height: canvas.height
        visible: false
        property var source: shape
        property color tint: lift.ink
        fragmentShader: "qrc:/shaders/tint.frag.qsb"
    }

    BlurredCopy {
        x: -lift.room
        y: -lift.room + lift.drop
        width: canvas.width
        height: canvas.height
        opacity: lift.depth
        source: inked
        sigma: lift.sigma
    }

    Item {
        id: canvas
        x: -lift.room
        y: -lift.room
        width: lift.width + 2 * lift.room
        height: lift.height + 2 * lift.room

        Item {
            id: holder
            x: lift.room
            y: lift.room
            width: lift.width
            height: lift.height
        }
    }
}
