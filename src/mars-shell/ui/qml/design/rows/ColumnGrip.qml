pragma ComponentBehavior: Bound
import QtQuick

Item {
    id: grip

    property real size: 0
    readonly property bool active: drag.active || hover.hovered
    signal resized(real wanted, bool all)
    signal fitAsked()

    property real base: 0

    implicitWidth: Tokens.resizeGrip / 2
    implicitHeight: Tokens.resizeGrip

    Row {
        anchors.centerIn: parent
        spacing: 2
        Repeater {
            model: 2
            RoundedBox {
                width: 1
                height: grip.height - Tokens.gripInset
                radius: width / 2
                color: Theme.alpha(Theme.fg, grip.active ? Tokens.focusAlpha : Tokens.quietAlpha)
                Behavior on color { ColorAnimation { duration: Tokens.stateMs } }
            }
        }
    }
    HoverHandler { id: hover; cursorShape: Qt.SplitHCursor }
    DragHandler {
        id: drag
        target: null
        yAxis.enabled: false
        dragThreshold: 0
        onActiveChanged: if (active) grip.base = grip.size
        onTranslationChanged: if (active) grip.resized(grip.base + translation.x, centroid.modifiers & Qt.AltModifier)
    }
    TapHandler {
        gesturePolicy: TapHandler.ReleaseWithinBounds
        onDoubleTapped: grip.fitAsked()
    }
}
