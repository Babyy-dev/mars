pragma ComponentBehavior: Bound
import QtQuick

QtObject {
    id: swipe

    required property string output
    property bool listening: true

    signal followed(int to, real shift)
    signal released()

    function heard(stroke: var): void {
        if (!stroke || Core.stale)
            return
        if (stroke.monitor !== output)
            return
        if (stroke.phase === "end")
            released()
        else
            followed(stroke.to, stroke.shift)
    }

    property Connections coreLost: Connections {
        target: Core
        function onStaleChanged() {
            if (Core.stale)
                swipe.released()
        }
    }

    property Topic strokes: Topic {
        name: swipe.listening && Core.catalog.indexOf("hypr.swipe") >= 0 ? "hypr.swipe" : ""
        onChanged: swipe.heard(value)
    }
}
