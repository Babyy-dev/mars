pragma ComponentBehavior: Bound
import QtQuick

Rectangle {
    id: portrait

    property real deviceWidth: 0
    property real deviceHeight: 0
    property var shape: null
    property string mark: ""
    readonly property real fill: 0.72
    readonly property real popFrom: 0.6
    readonly property real fallbackAspect: 9 / 19.5
    readonly property real aspect: deviceWidth > 0 && deviceHeight > 0 ? deviceWidth / deviceHeight : fallbackAspect
    readonly property real room: Math.min(width, height) * fill
    readonly property bool done: mark === "done"
    readonly property bool refused: mark === "declined" || mark === "failed"

    radius: Tokens.inner
    color: Theme.alpha(Theme.fg, Tokens.fill)

    onMarkChanged: {
        if (done || refused) {
            pop.jump(popFrom)
            pop.target = 1
        }
    }

    DeviceOutline {
        anchors.centerIn: parent
        width: Math.round(portrait.aspect >= 1 ? portrait.room : portrait.room * portrait.aspect)
        height: Math.round(portrait.aspect >= 1 ? portrait.room / portrait.aspect : portrait.room)
        shape: portrait.shape
        opacity: portrait.mark === "declined" ? Tokens.disabledAlpha : 1
    }
    Spinner {
        anchors.centerIn: parent
        spinning: portrait.mark === "busy"
        visible: spinning
    }
    Badge {
        anchors.centerIn: parent
        visible: portrait.done || portrait.refused
        tone: portrait.refused ? "danger" : portrait.done ? "on" : ""
        glyph: portrait.done ? Tokens.glyphCheck : portrait.mark === "failed" ? Tokens.glyphExclamation : Tokens.glyphClose
        scale: pop.value
    }
    Spring { id: pop; feel: Tokens.springy(Feels.pop); target: 1 }
}
