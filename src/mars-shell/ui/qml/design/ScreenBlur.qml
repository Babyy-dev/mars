pragma ComponentBehavior: Bound
import QtQuick

Item {
    id: blur

    required property Item source
    property bool shown: true
    readonly property real shrink: 0.25
    readonly property real sigma: 20
    readonly property real dimOver: 0.55
    readonly property real dimBare: 0.92

    BlurredCopy {
        anchors.fill: parent
        source: blur.source
        sigma: blur.sigma
        shrink: blur.shrink
        visible: blur.shown
    }
    Rectangle {
        anchors.fill: parent
        color: Theme.alpha(Theme.bg, blur.shown ? blur.dimOver : blur.dimBare)
    }
}
