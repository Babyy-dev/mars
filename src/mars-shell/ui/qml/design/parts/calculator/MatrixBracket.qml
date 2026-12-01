pragma ComponentBehavior: Bound
import QtQuick

Item {
    id: bracket

    property bool closing: false
    property real tick: Tokens.calculatorBracketTick
    property color ink: Theme.alpha(Theme.fg, Tokens.secondaryAlpha)

    implicitWidth: Math.max(tick, Tokens.calculatorBracketWidth)

    Rectangle {
        x: bracket.closing ? bracket.width - width : 0
        width: Tokens.calculatorBracketWidth
        height: bracket.height
        color: bracket.ink
    }
    Rectangle {
        visible: bracket.tick > 0
        width: bracket.width
        height: Tokens.calculatorBracketWidth
        color: bracket.ink
    }
    Rectangle {
        visible: bracket.tick > 0
        y: bracket.height - height
        width: bracket.width
        height: Tokens.calculatorBracketWidth
        color: bracket.ink
    }
}
