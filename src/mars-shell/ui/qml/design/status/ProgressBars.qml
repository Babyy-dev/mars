pragma ComponentBehavior: Bound
import QtQuick

Row {
    id: bars
    property int count: 0
    property int current: 0
    property real progress: 0
    property color ink: "white"
    readonly property int barHeight: 3
    readonly property real trackAlpha: 0.25
    spacing: Tokens.chatMarkGap
    height: barHeight

    Repeater {
        model: bars.count
        RoundedBox {
            id: track
            required property int index
            width: (bars.width - (bars.count - 1) * bars.spacing) / Math.max(1, bars.count)
            height: bars.barHeight
            radius: height / 2
            color: Qt.rgba(bars.ink.r, bars.ink.g, bars.ink.b, bars.trackAlpha)
            RoundedBox {
                height: parent.height
                radius: parent.radius
                color: bars.ink
                width: track.width
                transform: Scale { xScale: track.index < bars.current ? 1 : track.index === bars.current ? Tokens.unit(bars.progress) : 0 }
            }
        }
    }
}
