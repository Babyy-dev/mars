pragma ComponentBehavior: Bound
import QtQuick

RoundedBox {
    required property real length
    property real thick: 3

    width: length
    height: thick
    radius: thick / 2
    color: Theme.alpha(Theme.fg, Tokens.secondaryAlpha)
}
