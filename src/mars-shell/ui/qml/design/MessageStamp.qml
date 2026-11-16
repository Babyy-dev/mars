pragma ComponentBehavior: Bound
import QtQuick

Txt {
    id: stamp

    property string at
    property string ticks
    readonly property real leading: 10
    readonly property var tickGlyphs: ({ sending: "\u{F0150}", sent: "\u{F012C}", delivered: "\u{F012D}",
                                         read: "\u{F012D}", failed: "\u{F0026}" })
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
