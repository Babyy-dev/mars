pragma ComponentBehavior: Bound
import QtQuick

Item {
    id: spinner

    property bool spinning: false
    property color color: Theme.alpha(Theme.fg, 0.55)
    readonly property bool mapped: OnScreen.shown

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
            duration: Tokens.spinMs
            loops: Animation.Infinite
            running: spinner.spinning && spinner.mapped
        }
    }
}
