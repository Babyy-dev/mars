pragma ComponentBehavior: Bound
import QtQuick

Item {
    id: line

    property string glyph
    property string where
    property string before
    property string after
    property bool same: false
    property string problem
    property string warning

    readonly property bool bad: problem !== ""
    readonly property string why: bad ? problem : warning
    readonly property int padX: 8
    readonly property int padY: 4
    readonly property int glyphColumn: 18
    readonly property int arrowColumn: 14
    readonly property real afterShare: 1.25
    readonly property real badGroundAlpha: 0.08
    readonly property real nameRoom: Math.max(0, width - 2 * padX - glyphColumn - arrowColumn - 3 * Tokens.gap)
    readonly property real beforeWidth: nameRoom / (1 + afterShare)

    implicitHeight: 2 * padY + names.height + (why !== "" ? reason.implicitHeight : 0)

    RoundedBox {
        anchors.fill: parent
        visible: line.bad
        radius: Tokens.small
        color: Theme.alpha(Theme.red, line.badGroundAlpha)
    }
    Row {
        id: names
        x: line.padX
        y: line.padY
        height: newName.implicitHeight
        spacing: Tokens.gap
        Glyph {
            width: line.glyphColumn
            height: parent.height
            text: line.glyph
            font.pixelSize: Tokens.body
            color: Theme.alpha(Theme.fg, Tokens.iconAlpha)
        }
        Item {
            width: line.beforeWidth
            height: parent.height
            Txt {
                id: place
                width: Math.min(implicitWidth, parent.width / 2)
                height: parent.height
                elide: Text.ElideMiddle
                text: line.where
                color: Theme.alpha(Theme.fg, Tokens.tertiaryAlpha)
            }
            Txt {
                id: oldName
                x: place.width
                width: parent.width - x
                height: parent.height
                elide: Text.ElideMiddle
                text: line.before
                color: Theme.alpha(Theme.fg, Tokens.secondaryAlpha)
                TipHover { text: oldName.truncated ? line.where + line.before : "" }
            }
        }
        Txt {
            width: line.arrowColumn
            height: parent.height
            horizontalAlignment: Text.AlignHCenter
            text: "→"
            color: Theme.alpha(Theme.fg, Tokens.tertiaryAlpha)
        }
        Txt {
            id: newName
            width: line.nameRoom - line.beforeWidth
            elide: Text.ElideMiddle
            text: line.after
            color: line.bad ? Theme.red : line.same ? Theme.alpha(Theme.fg, Tokens.tertiaryAlpha) : Theme.fgBright
            TipHover { text: newName.truncated ? line.after : "" }
        }
    }
    Txt {
        id: reason
        x: names.x + line.glyphColumn + Tokens.gap
        y: names.y + names.height
        width: line.width - x - line.padX
        visible: line.why !== ""
        role: "sub"
        wrapMode: Text.WrapAtWordBoundaryOrAnywhere
        text: line.why
        color: Tokens.tone(line.bad ? "danger" : "attention", Theme.fg)
    }
}
