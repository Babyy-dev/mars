pragma ComponentBehavior: Bound
import QtQuick

PinnedBar {
    id: pinBar

    property var pins: []
    property int at: 0
    signal picked(string messageId)

    readonly property int shownAt: Math.min(at, Math.max(0, pins.length - 1))

    visible: pins.length > 0
    height: visible ? implicitHeight : 0
    line: visible ? pins[shownAt].line : ""
    place: pins.length > 1 ? `${shownAt + 1} of ${pins.length}` : ""
    onClicked: {
        const shown = shownAt
        at = (shown + 1) % pins.length
        picked(pins[shown].id)
    }
}
