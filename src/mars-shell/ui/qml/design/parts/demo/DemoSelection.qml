pragma ComponentBehavior: Bound
import QtQuick

Item {
    id: selection

    required property bool shown
    required property point anchor
    required property point reach
    required property real dimAlpha

    readonly property bool drawing: anchor.x >= 0
    readonly property rect hole: drawing ? Qt.rect(Math.min(anchor.x, reach.x), Math.min(anchor.y, reach.y),
        Math.abs(reach.x - anchor.x), Math.abs(reach.y - anchor.y)) : Qt.rect(0, 0, 0, 0)

    opacity: Math.max(0, fade.value)
    visible: opacity > 0.01

    Spring { id: fade; feel: Feels.fade; target: selection.shown ? 1 : 0 }

    Rectangle { width: parent.width; height: selection.hole.y; color: Theme.alpha(Theme.bg, selection.dimAlpha) }
    Rectangle {
        y: selection.hole.y + selection.hole.height
        width: parent.width
        height: parent.height - y
        color: Theme.alpha(Theme.bg, selection.dimAlpha)
    }
    Rectangle {
        y: selection.hole.y
        width: selection.hole.x
        height: selection.hole.height
        color: Theme.alpha(Theme.bg, selection.dimAlpha)
    }
    Rectangle {
        x: selection.hole.x + selection.hole.width
        y: selection.hole.y
        width: parent.width - x
        height: selection.hole.height
        color: Theme.alpha(Theme.bg, selection.dimAlpha)
    }
    Rectangle {
        visible: selection.drawing
        x: selection.hole.x
        y: selection.hole.y
        width: selection.hole.width
        height: selection.hole.height
        color: "transparent"
        border.width: 1
        border.color: Theme.accent
    }
}
