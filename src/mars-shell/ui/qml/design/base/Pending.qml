pragma ComponentBehavior: Bound
import QtQuick

Timer {
    id: pending

    property bool active: false
    property bool shown: false

    interval: Tokens.pendingShownAfterMs
    running: active && !shown
    onTriggered: shown = true
    onActiveChanged: if (!active) shown = false
}
