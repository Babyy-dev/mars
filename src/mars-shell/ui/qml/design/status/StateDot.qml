pragma ComponentBehavior: Bound
import QtQuick

RoundedBox {
    id: dot
    property string tone: ""
    readonly property int side: 7
    width: side
    height: side
    radius: side / 2
    color: Tokens.tone(tone, Theme.alpha(Theme.fg, Tokens.quietAlpha))
}
