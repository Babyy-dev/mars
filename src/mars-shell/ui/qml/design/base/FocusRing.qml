pragma ComponentBehavior: Bound
import QtQuick

RoundedBox {
    id: ring

    required property Item around
    required property real cornerRadius

    x: around.x - Tokens.focusRingWidth
    y: around.y - Tokens.focusRingWidth
    width: around.width + 2 * Tokens.focusRingWidth
    height: around.height + 2 * Tokens.focusRingWidth
    radius: cornerRadius + Tokens.focusRingWidth
    color: "transparent"
    border.width: Tokens.focusRingWidth
    border.color: Theme.alpha(Theme.fg, Tokens.focusRingAlpha)
}
