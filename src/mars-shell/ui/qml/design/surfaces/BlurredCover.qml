pragma ComponentBehavior: Bound
import QtQuick

Item {
    id: cover

    required property Item behind
    default property alias content: entrance.content
    readonly property bool moving: entrance.moving || ground.moving
    readonly property bool covering: visible && ground.shownFully && !ground.leaving

    readonly property real groundAlpha: 0.72
    readonly property real blurSigma: 16
    readonly property real blurShrink: 0.125

    function enter(): void {
        ground.enter()
        entrance.enter()
    }
    function leave(): void {
        ground.leave(null)
        entrance.leave(null)
    }

    Presence {
        id: ground
        anchors.fill: parent
        shrink: 1
        cache: false
        BlurredCopy {
            width: cover.width
            height: cover.height
            source: cover.visible ? cover.behind : null
            hidesSource: cover.covering
            sigma: cover.blurSigma
            shrink: cover.blurShrink
        }
        Rectangle {
            width: cover.width
            height: cover.height
            color: Qt.rgba(0, 0, 0, cover.groundAlpha)
        }
    }
    Presence {
        id: entrance
        anchors.fill: parent
    }
}
