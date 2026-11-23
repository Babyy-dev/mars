pragma ComponentBehavior: Bound
import QtQuick

Row {
    id: line
    property string code
    property int entered: 0
    readonly property int typed: Math.min(entered, code.length)

    Txt {
        visible: line.typed > 0
        role: "display"
        num: true
        font.letterSpacing: Tokens.codeTracking
        color: Theme.alpha(Theme.fg, Tokens.codeTypedAlpha)
        text: line.code.slice(0, line.typed)
    }
    Txt {
        role: "display"
        num: true
        font.letterSpacing: Tokens.codeTracking
        text: line.code.slice(line.typed)
    }
}
