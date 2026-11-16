pragma ComponentBehavior: Bound
import QtQuick

Item {
    id: mark
    property int place: 0
    readonly property var frames: ["·", "✢", "*", "✶", "✻", "✽", "✽", "✻", "✶", "*", "✢", "·"]
    readonly property int spread: 7
    width: Tokens.workingMark + Tokens.subLeadGap
    height: Tokens.workingMark
    GlyphSpinner {
        size: Tokens.workingMark
        frames: mark.frames
        spinning: true
        start: mark.place * mark.spread
        color: Tokens.clawdColour
    }
}
