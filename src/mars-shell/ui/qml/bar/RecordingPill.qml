pragma ComponentBehavior: Bound
import QtQuick

Reveal {
    id: reveal

    required property Topic record
    readonly property real sideMargin: 6
    readonly property real inset: 9
    readonly property real gap: 5
    readonly property real hoverShade: 1.1

    open: record.data.on ?? false
    slideRight: false
    keepRoom: true

    Item {
        width: recPill.width + 2 * reveal.sideMargin
        height: Tokens.barModuleHeight
        Rectangle {
            id: recPill
            x: reveal.sideMargin
            width: recRow.implicitWidth + 2 * reveal.inset
            height: Tokens.barModuleHeight
            radius: height / 2
            color: recMouse.containsMouse ? Theme.shade(Theme.red, reveal.hoverShade) : Theme.red
            Row {
                id: recRow
                x: reveal.inset
                height: parent.height
                spacing: reveal.gap
                Glyph {
                    height: parent.height
                    text: Tokens.glyphRecord
                    color: Theme.bg
                    font.pixelSize: Tokens.secondary
                    font.weight: Font.Bold
                    opacity: (reveal.record.data.beat ?? false) ? Tokens.tertiaryAlpha : 1
                    Behavior on opacity { NumberAnimation { duration: Tokens.beatMs } }
                }
                Txt {
                    height: parent.height
                    text: Format.clock(reveal.record.data.seconds ?? 0)
                    color: Theme.bg
                    num: true
                    font.family: Tokens.fontMono
                    size: Tokens.secondary
                    font.weight: Font.Bold
                }
            }
            MouseArea {
                id: recMouse
                anchors.fill: parent
                hoverEnabled: true
                acceptedButtons: Qt.AllButtons
                onEntered: Tip.hover(recPill, "Recording · click to stop", mouseX, mouseY)
                onExited: Tip.leave(recPill)
                onPressed: Tip.leave(recPill)
                onReleased: if (containsMouse) Core.call("record.toggle")
            }
        }
    }
}
