pragma ComponentBehavior: Bound
import QtQuick

Item {
    id: stop

    required property real amount
    required property real diameter
    readonly property real s: Tokens.unit(amount)
    readonly property real r: diameter / 2 * (0.6 + 0.4 * s)

    visible: amount > 0.01

    RoundedBox { x: -stop.r; y: -stop.r; width: 2 * stop.r; height: width; radius: stop.r; color: Theme.alpha(Theme.fg, 0.12 * stop.s) }
    RoundedBox { x: -4.5 * stop.s; y: x; width: 9 * stop.s; height: width; radius: 2; color: Theme.alpha(Theme.fg, 0.9 * stop.s) }
}
