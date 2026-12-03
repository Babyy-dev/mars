pragma ComponentBehavior: Bound
import QtQuick

Column {
    id: history

    property list<real> levels
    property int span: 60
    property string caption
    property string readout
    readonly property int hoveredIndex: trace.pointedIndex
    readonly property int traceHeight: 44
    readonly property real curveLine: 1.5
    readonly property real fillAlpha: 0.14
    readonly property real guideAlpha: 0.07
    readonly property real crossAlpha: 0.5
    readonly property int dotSize: 7
    readonly property int dotRing: 2

    spacing: Tokens.subLeadGap

    Item {
        width: history.width
        height: Math.max(captionText.implicitHeight, readoutText.implicitHeight)
        Txt {
            id: captionText
            width: Math.min(implicitWidth, parent.width - readoutText.width - Tokens.gap)
            role: "caption"
            elide: Text.ElideRight
            text: history.caption
        }
        Txt {
            id: readoutText
            anchors.right: parent.right
            role: "caption"
            num: true
            color: Theme.fg
            text: history.readout
        }
    }
    Item {
        width: history.width
        height: history.traceHeight

        LevelTrace {
            id: trace
            anchors.fill: parent
            levels: history.levels
            span: history.span
            color: Theme.accent
            fill: Theme.alpha(Theme.accent, history.fillAlpha)
            guide: Theme.alpha(Theme.fg, history.guideAlpha)
            floor: Theme.alpha(Theme.fg, Tokens.trackAlpha)
            line: history.curveLine
            pointerX: hover.hovered ? hover.point.position.x : -1
        }
        Item {
            anchors.fill: parent
            opacity: trace.pointedIndex >= 0 ? 1 : 0
            Behavior on opacity { NumberAnimation { duration: Tokens.stateMs } }
            Rectangle {
                x: Math.round(trace.pointedAt.x - width / 2)
                width: 1
                height: parent.height
                color: Theme.alpha(Theme.fg, history.crossAlpha)
            }
            RoundedBox {
                x: trace.pointedAt.x - width / 2
                y: trace.pointedAt.y - height / 2
                width: history.dotSize + 2 * history.dotRing
                height: width
                radius: width / 2
                color: Theme.mix(Theme.bg, Theme.fg, Tokens.fill)
                RoundedBox {
                    anchors.centerIn: parent
                    width: history.dotSize
                    height: width
                    radius: width / 2
                    color: Theme.accent
                }
            }
        }
        HoverHandler { id: hover }
    }
}
