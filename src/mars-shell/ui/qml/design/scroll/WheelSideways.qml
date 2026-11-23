pragma ComponentBehavior: Bound
import QtQuick

WheelHandler {
    required property Flickable flickable

    enabled: flickable.contentWidth > flickable.width
    orientation: Qt.Vertical
    onWheel: event => {
        const most = Math.max(0, flickable.contentWidth - flickable.width)
        flickable.contentX = Math.max(0, Math.min(most, flickable.contentX - event.angleDelta.y / Tokens.wheelNotch * Tokens.stripWheelStep))
    }
}
