pragma ComponentBehavior: Bound
import QtQuick

RoundedBox {
    id: slot

    property bool shown: false

    radius: Tokens.small
    color: Theme.alpha(Theme.fg, Tokens.fill)
    border.width: 1
    border.color: Theme.alpha(Theme.fg, Tokens.divider)
    opacity: Math.max(0, fade.value)
    visible: opacity > 0.01

    Spring { id: fade; feel: Feels.fade; target: slot.shown ? 1 : 0 }
}
