pragma ComponentBehavior: Bound
import QtQuick

Item {
    id: bubble

    property bool mine: false
    property bool bare: false
    property bool flush: false
    property bool lit: false
    property real contentWidth: column.implicitWidth
    default property alias content: column.data

    readonly property real padTop: 6
    readonly property real padSide: 10
    readonly property real padBottom: 5
    readonly property real bareSide: 2
    readonly property real mineAlpha: 0.30
    readonly property real ringWidth: 2
    readonly property real ringAlpha: 0.8
    readonly property real side: flush ? 0 : bare ? bareSide : padSide
    readonly property real insetTop: bare || flush ? 0 : padTop
    readonly property real insetBottom: bare || flush ? 0 : padBottom

    implicitWidth: contentWidth + 2 * side
    implicitHeight: column.implicitHeight + insetTop + insetBottom

    Rectangle {
        anchors.fill: parent
        radius: Tokens.inner
        visible: !bubble.bare && !bubble.flush
        color: bubble.mine ? Theme.alpha(Theme.accent, bubble.mineAlpha) : Theme.alpha(Theme.fg, Tokens.fill)
    }
    Rectangle {
        anchors.fill: parent
        anchors.margins: -bubble.ringWidth
        radius: Tokens.inner + bubble.ringWidth
        color: "transparent"
        border.width: bubble.ringWidth
        border.color: Theme.alpha(Theme.accent, bubble.ringAlpha)
        opacity: bubble.lit ? 1 : 0
        Behavior on opacity { NumberAnimation { duration: Tokens.stateMs } }
    }
    Column {
        id: column
        x: bubble.side
        y: bubble.insetTop
        width: bubble.contentWidth
    }
}
