pragma ComponentBehavior: Bound
import QtQuick

RoundedBox {
    property real level: 0
    property real firm: 0
    property real easedLevel: level

    color: Theme.alpha(Theme.fg, Math.max(firm, easedLevel))
    Behavior on easedLevel { NumberAnimation { duration: Tokens.stateMs } }
}
