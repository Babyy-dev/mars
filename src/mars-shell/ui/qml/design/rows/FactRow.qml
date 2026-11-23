pragma ComponentBehavior: Bound
import QtQuick

Item {
    id: fact

    property string glyph
    property string title
    property string value
    property real level: -1

    width: parent ? parent.width : implicitWidth
    implicitHeight: Math.max(words.implicitHeight, shown.implicitHeight + (meter.visible ? Tokens.factBarGap + meter.height : 0)) + 2 * Tokens.factPadY

    Row {
        id: words
        y: Tokens.factPadY
        spacing: Tokens.controlGap
        Glyph {
            width: Tokens.factGlyph
            height: name.height
            text: fact.glyph
            font.pixelSize: Tokens.secondary
            color: Theme.alpha(Theme.fg, Tokens.secondaryAlpha)
        }
        Txt {
            id: name
            role: "meta"
            text: fact.title
        }
    }
    Txt {
        id: shown
        anchors.right: parent.right
        y: Tokens.factPadY
        width: Math.min(implicitWidth, fact.width - words.implicitWidth - Tokens.controlGap)
        horizontalAlignment: Text.AlignRight
        elide: Text.ElideRight
        role: "meta"
        num: true
        color: Theme.fg
        text: fact.value
    }
    LevelBar {
        id: meter
        visible: fact.level >= 0
        anchors.right: parent.right
        y: shown.y + shown.height + Tokens.factBarGap
        width: Tokens.factBarWidth
        thick: Tokens.transferBar
        value: fact.level
    }
}
