pragma ComponentBehavior: Bound
import QtQuick

Item {
    id: word

    required property string text
    required property real start
    required property real end
    required property bool spaced
    required property real now
    required property bool singing
    required property real lit
    required property real alpha
    required property font font
    property real spaceWidth: 0

    readonly property real unlitAlpha: 0.35
    readonly property int softEdge: 22
    readonly property real lift: 1.5
    readonly property real heldFrom: 1.0
    readonly property int glowRadius: 9
    readonly property real glowAlpha: 0.8
    readonly property real swell: 0.04

    readonly property real lasts: end - start
    readonly property real sung: !singing ? 1
                               : lasts > 0 ? Tokens.unit((now - start) / lasts)
                               : now >= start ? 1 : 0
    readonly property real held: singing && lasts >= heldFrom && sung > 0 && sung < 1 ? Math.sin(Math.PI * sung) : 0
    readonly property bool lighting: singing || lit > 1e-3

    implicitWidth: label.implicitWidth + (spaced ? spaceWidth : 0)
    implicitHeight: label.implicitHeight

    Item {
        id: lamp
        x: -word.glowRadius
        y: -word.glowRadius
        width: label.implicitWidth + 2 * word.glowRadius
        height: label.implicitHeight + 2 * word.glowRadius
        layer.enabled: word.lighting
        layer.effect: ShaderEffect {
            property size size: Qt.size(lamp.width, lamp.height)
            property real front: word.glowRadius + word.sung * (label.implicitWidth + word.softEdge) - word.softEdge / 2
            property real edge: word.softEdge
            property real litAlpha: word.alpha
            property real unlitAlpha: Math.min(word.alpha, word.unlitAlpha)
            property real glow: word.glowAlpha * word.held
            property real glowRadius: word.glowRadius
            fragmentShader: "qrc:/shaders/wipe.frag.qsb"
        }
        transform: [
            Scale {
                origin.x: lamp.width / 2
                origin.y: lamp.height / 2
                xScale: 1 + word.swell * word.held
                yScale: 1 + word.swell * word.held
            },
            Translate { y: -word.lift * word.lit * (1 - Math.pow(1 - word.sung, 3)) }
        ]

        Txt {
            id: label
            x: word.glowRadius
            y: word.glowRadius
            text: word.text
            font: word.font
            color: word.lighting ? Theme.fg : Theme.alpha(Theme.fg, word.alpha)
        }
    }
}
