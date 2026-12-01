pragma ComponentBehavior: Bound
import QtQuick

RoundedBox {
    id: indicator

    required property Flickable flickable
    readonly property real inset: 2
    readonly property real minLength: 24
    readonly property real room: width + 2 * inset
    readonly property real overflow: Math.max(1, flickable.contentHeight - flickable.height)
    readonly property real scrolledShare: Math.max(0, Math.min(1, (flickable.contentY - flickable.originY) / overflow))

    function flash(): void {
        opacity = 1
        hide.restart()
    }

    visible: flickable.contentHeight > flickable.height
    x: parent.width - width - inset
    y: inset + (flickable.height - 2 * inset - height) * scrolledShare
    width: 3
    height: Math.max(minLength, (flickable.height - 2 * inset) * flickable.height / Math.max(1, flickable.contentHeight))
    radius: width / 2
    color: Theme.alpha(Theme.fg, Tokens.scrollbarAlpha)
    opacity: 0
    Behavior on opacity { NumberAnimation { duration: Tokens.stateMs } }
    Timer { id: hide; interval: Tokens.scrollIndicatorMs; onTriggered: indicator.opacity = 0 }

    Connections {
        target: indicator.flickable
        function onContentYChanged() {
            if (indicator.visible)
                indicator.flash()
        }
    }
}
