pragma ComponentBehavior: Bound
import QtQuick

Txt {
    id: stamp

    property string at
    property string ticks
    readonly property real leading: 10
    readonly property var tickGlyphs: ({ sending: Tokens.glyphSchedule, sent: Tokens.glyphCheck, delivered: Tokens.glyphDelivered,
                                         read: Tokens.glyphDelivered, failed: Tokens.glyphError })
    readonly property string tick: tickGlyphs[ticks] ?? ""

    role: "caption"
    num: true
    text: tick !== "" ? `${at} ${tick}` : at
    color: ticks === "read" ? Theme.accent : ticks === "failed" ? Theme.red : Theme.alpha(Theme.fg, Tokens.tertiaryAlpha)
    HoverHandler {
        id: hover
        enabled: stamp.ticks === "failed"
        onHoveredChanged: hovered ? Tip.hover(stamp, "Not sent") : Tip.leave(stamp)
    }
}
