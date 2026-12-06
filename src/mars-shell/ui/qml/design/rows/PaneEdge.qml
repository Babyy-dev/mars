pragma ComponentBehavior: Bound
import QtQuick

Item {
    id: edge

    required property string name
    required property int standard
    required property int least
    required property int most
    property real room: most
    property bool growsLeft: false
    readonly property bool active: drag.active || hover.hovered
    readonly property real saved: prefs.data?.[`panes.${name}`] ?? standard
    readonly property real paneWidth: clamped(held >= 0 ? held : saved)

    property real held: -1
    property real base: 0

    onSavedChanged: if (!drag.active) held = -1

    function clamped(wanted: real): real {
        return Math.round(Math.max(least, Math.min(most, room, wanted)))
    }
    function save(width: var): void {
        Core.call("ui.pref.set", { key: `panes.${name}`, value: width }, Core.logged(`pane ${name}: width`))
    }

    width: Tokens.paneEdge

    Topic { id: prefs; name: "ui.prefs" }
    HoverHandler { id: hover; cursorShape: Qt.SplitHCursor }
    DragHandler {
        id: drag
        target: null
        yAxis.enabled: false
        dragThreshold: 0
        cursorShape: Qt.SplitHCursor
        onActiveChanged: {
            if (active) {
                edge.base = edge.paneWidth
                edge.held = edge.base
            } else {
                edge.held = edge.clamped(edge.held)
                edge.save(edge.held)
            }
        }
        onTranslationChanged: if (active) edge.held = edge.base + (edge.growsLeft ? -translation.x : translation.x)
    }
    TapHandler {
        gesturePolicy: TapHandler.ReleaseWithinBounds
        onDoubleTapped: {
            edge.held = edge.standard
            edge.save(null)
        }
    }
}
