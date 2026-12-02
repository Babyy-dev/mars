pragma ComponentBehavior: Bound
import QtQuick

Timer {
    id: rest

    property bool dragging: false
    property var preview: null
    property real asked: 0
    property bool waiting: false
    property bool previewed: false
    signal settled(real value, bool afterPreview)

    interval: Tokens.sliderRestMs
    onTriggered: dragging ? showPreview() : settle()

    function move(at: real): void {
        asked = at
        waiting = true
        restart()
    }
    function letGo(): void {
        if (waiting)
            settle()
    }
    function showPreview(): void {
        if (!preview)
            return
        preview(asked)
        previewed = true
    }
    function settle(): void {
        stop()
        waiting = false
        const afterPreview = previewed
        previewed = false
        settled(asked, afterPreview)
    }
}
