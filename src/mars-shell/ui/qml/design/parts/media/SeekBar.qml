pragma ComponentBehavior: Bound
import QtQuick

Item {
    id: seek

    property real length: 1
    property real value: 0
    property color color: Theme.fg
    readonly property bool held: drag.pressed
    readonly property real shown: held ? scrubbed : Math.max(0, Math.min(value, length))
    property real scrubbed: 0
    signal scrubbing(real value)
    signal released(real value)

    readonly property int lineY: 25
    readonly property real restingLine: 4
    readonly property real hoveredLine: 7
    readonly property real hoveredKnob: 6.5
    readonly property real heldKnob: 8.5
    readonly property var knobShadow: [1, 4, 0.28]
    readonly property real fillAlpha: 0.9
    readonly property real fraction: length > 0 ? shown / length : 0
    readonly property real overhang: heldKnob + knobShadow[0] + knobShadow[1]

    implicitHeight: 34

    function valueAt(x: real): real {
        return Tokens.unit(x / Math.max(1, width)) * length
    }
    function scrub(x: real): void {
        scrubbed = valueAt(x)
        scrubbing(scrubbed)
    }

    Spring { id: hover; feel: Feels.glide; target: hoverHandler.hovered || seek.held ? 1 : 0 }
    Spring { id: grab; feel: Feels.glide; target: seek.held ? 1 : 0 }

    ShaderEffect {
        x: -seek.overhang
        width: seek.width + 2 * seek.overhang
        height: seek.height
        property size size: Qt.size(width, height)
        property real lineY: seek.lineY
        property real thickness: seek.restingLine + (seek.hoveredLine - seek.restingLine) * hover.value
        property real playhead: seek.overhang + seek.width * seek.fraction
        property real overhang: seek.overhang
        property real knobRadius: seek.enabled ? seek.hoveredKnob * hover.value + (seek.heldKnob - seek.hoveredKnob) * grab.value : 0
        property color trackColor: Theme.alpha(seek.color, Tokens.trackAlpha)
        property color fillColor: Theme.alpha(seek.color, seek.fillAlpha)
        property color knobColor: seek.color
        property vector3d knobShadow: Qt.vector3d(seek.knobShadow[0], seek.knobShadow[1], seek.knobShadow[2])
        fragmentShader: "qrc:/shaders/seekbar.frag.qsb"
    }

    HoverHandler { id: hoverHandler }
    MouseArea {
        id: drag
        anchors.fill: parent
        enabled: seek.enabled
        preventStealing: true
        onPressed: mouse => seek.scrub(mouse.x)
        onPositionChanged: mouse => seek.scrub(mouse.x)
        onReleased: mouse => {
            seek.scrub(mouse.x)
            seek.released(seek.scrubbed)
        }
    }
}
