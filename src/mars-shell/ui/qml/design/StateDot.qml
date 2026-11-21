pragma ComponentBehavior: Bound
import QtQuick

Rectangle {
    id: dot
    property string tone: ""
    readonly property int side: 7
    width: side
    height: side
    radius: side / 2
    color: tone === "on" ? Theme.accent : tone === "attention" ? Theme.orange
         : tone === "alert" ? Theme.red : Theme.alpha(Theme.fg, Tokens.quietAlpha)
}
