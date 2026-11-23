pragma ComponentBehavior: Bound
import QtQuick

Item {
    id: spinner

    property bool spinning: false
    property color color: Theme.alpha(Theme.fg, 0.55)
    readonly property real turnS: 0.9
    readonly property bool mapped: visible && Window.window !== null && Window.window.visible

    implicitWidth: 14
    implicitHeight: 14

    Arc {
        id: arc
        anchors.centerIn: parent
        width: Math.min(parent.width, parent.height)
        height: width
        visible: spinner.spinning
        color: spinner.color
        line: 1.75
        sweep: 0.75
        RotationAnimator on rotation {
            from: 0
            to: 360
            duration: spinner.turnS * 1000
            loops: Animation.Infinite
            running: spinner.spinning && spinner.mapped
        }
    }
}
