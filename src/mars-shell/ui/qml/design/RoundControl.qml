pragma ComponentBehavior: Bound
import QtQuick

Nudge {
    id: control

    property string glyph
    property string caption
    property bool captioned: true
    property bool on: false
    property string kind: ""
    property bool compact: false
    property string tip
    signal clicked()

    readonly property real side: compact ? Tokens.roundControlCompact : Tokens.roundControl
    readonly property real restAlpha: 0.16
    readonly property real hoverAlpha: 0.26
    readonly property real pressAlpha: 0.34
    readonly property real onAlpha: 0.92
    readonly property real hoverShade: 1.1
    readonly property real deepShade: 0.8
    readonly property color filled: kind === "stop" ? Theme.red : kind === "go" ? Theme.shade(Theme.green, deepShade) : "white"

    readonly property real captionHeight: label.implicitHeight

    pressed: tap.pressed
    opacity: enabled ? 1 : Tokens.disabledAlpha
    implicitWidth: side
    implicitHeight: side + (captioned ? Tokens.roundControlCaptionGap + label.implicitHeight : 0)
    onTipChanged: if (hover.hovered) Tip.hover(control, tip)

    Rectangle {
        id: disc
        anchors.horizontalCenter: parent.horizontalCenter
        width: control.side
        height: control.side
        radius: width / 2
        color: control.kind !== "" ? (hover.hovered ? Theme.shade(control.filled, control.hoverShade) : control.filled)
             : control.on ? Qt.rgba(1, 1, 1, control.onAlpha)
             : Qt.rgba(1, 1, 1, tap.pressed ? control.pressAlpha : hover.hovered ? control.hoverAlpha : control.restAlpha)
        Behavior on color { ColorAnimation { duration: Tokens.stateMs } }
        Glyph {
            anchors.centerIn: parent
            text: control.glyph
            font.pixelSize: control.compact ? Tokens.glyph : Tokens.roundControlGlyph
            color: control.on && control.kind === "" ? "black" : "white"
            Behavior on color { ColorAnimation { duration: Tokens.stateMs } }
        }
        HoverHandler {
            id: hover
            cursorShape: Qt.PointingHandCursor
            onHoveredChanged: if (control.tip !== "") hovered ? Tip.hover(control, control.tip) : Tip.leave(control)
        }
        TapHandler {
            id: tap
            gesturePolicy: TapHandler.ReleaseWithinBounds
            onTapped: control.clicked()
        }
    }
    StageLabel {
        id: label
        anchors.horizontalCenter: parent.horizontalCenter
        y: control.side + Tokens.roundControlCaptionGap
        opacity: captionShown.value
        visible: opacity > 0.001
        role: "caption"
        quiet: true
        text: control.caption
    }
    Spring { id: captionShown; feel: Feels.fade; target: control.captioned ? 1 : 0 }
}
