pragma ComponentBehavior: Bound
import QtQuick

Rectangle {
    property real level: 0

    color: Theme.alpha(Theme.fg, level)
    Behavior on color { ColorAnimation { duration: Tokens.stateMs } }
}
