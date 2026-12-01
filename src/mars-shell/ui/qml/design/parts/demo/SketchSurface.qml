pragma ComponentBehavior: Bound
import QtQuick

RoundedBox {
    radius: Tokens.small
    color: Theme.alpha(Theme.surface, Tokens.glassAlpha)
    border.width: 1
    border.color: Theme.alpha(Theme.fg, Tokens.divider)
}
