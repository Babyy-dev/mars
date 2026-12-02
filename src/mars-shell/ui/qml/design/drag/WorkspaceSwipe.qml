pragma ComponentBehavior: Bound
import QtQuick

QtObject {
    id: swipe

    required property string output
    property bool listening: true
    readonly property bool focused: Shell.focusedOutput === output

    signal followed(int from, int to, real progress)
    signal released()

    function heard(stroke: var): void {
        if (!stroke || Core.stale)
            return
        if (stroke.phase === "end")
            released()
        else if (focused)
            followed(stroke.from, stroke.to, stroke.progress)
    }

    property Connections coreLost: Connections {
        target: Core
        function onStaleChanged() {
            if (Core.stale)
                swipe.released()
        }
    }

    property Topic strokes: Topic {
        name: swipe.listening && Core.catalog.indexOf("gesture.swipe") >= 0 ? "gesture.swipe" : ""
        onChanged: swipe.heard(value)
    }
}
