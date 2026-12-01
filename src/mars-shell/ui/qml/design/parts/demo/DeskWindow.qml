pragma ComponentBehavior: Bound
import QtQuick

Item {
    id: frame

    property bool active: false
    property color ground: Theme.bg
    default property alias content: inner.data

    readonly property real border: Tokens.hyprBorder
    readonly property real corner: Tokens.hyprRounding

    Shadow {
        card: frame
        radius: frame.corner
        layers: [[14, 40, 0.38], [0, 0, 0]]
        room: [40, 26, 56]
    }
    RoundedBox {
        anchors.fill: parent
        radius: frame.corner
        color: Theme.alpha(Theme.surface, 0.9)
        gradient: frame.active ? edge : null
        Gradient {
            id: edge
            orientation: Gradient.Horizontal
            GradientStop { position: 0; color: Theme.accent }
            GradientStop { position: 1; color: Theme.accentAlt }
        }
    }
    RoundedBox {
        id: inner
        x: frame.border
        y: frame.border
        width: frame.width - 2 * frame.border
        height: frame.height - 2 * frame.border
        radius: frame.corner - frame.border
        color: frame.ground
        clip: true
    }
}
