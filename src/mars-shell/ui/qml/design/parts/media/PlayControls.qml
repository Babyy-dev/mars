pragma ComponentBehavior: Bound
import QtQuick

Item {
    id: controls

    required property bool playing
    required property real position
    required property real length
    property bool busy: false
    signal toggled()
    signal seeked(real seconds)

    implicitHeight: Math.max(button.height, bar.implicitHeight)

    PlayButton {
        id: button
        anchors.verticalCenter: parent.verticalCenter
        playing: controls.playing
        busy: controls.busy
        onClicked: controls.toggled()
    }
    SeekBar {
        id: bar
        x: button.width + Tokens.iconGap
        width: times.x - x - Tokens.iconGap
        anchors.verticalCenter: parent.verticalCenter
        anchors.verticalCenterOffset: implicitHeight / 2 - lineY
        enabled: controls.length > 0
        length: controls.length
        value: controls.position
        onReleased: seconds => controls.seeked(seconds)
    }
    Txt {
        id: times
        anchors.right: parent.right
        anchors.verticalCenter: parent.verticalCenter
        role: "caption"
        num: true
        text: controls.length > 0 ? "-" + Format.clock(controls.length - bar.shown) : Format.clock(bar.shown)
    }
}
