pragma ComponentBehavior: Bound
import QtQuick

Item {
    id: bar
    property real capacity: 0
    property real limit: 100
    property color color: Theme.fg
    readonly property real cut: limit < 100 ? Math.round(width * limit / 100) : width + 2
    implicitHeight: 8

    component Pill: Item {
        RoundedBox {
            width: bar.width
            height: bar.height
            radius: height / 2
            color: Theme.alpha(bar.color, Tokens.trackAlpha)
        }
        RoundedBox {
            visible: bar.capacity > 0
            width: Math.max(bar.width * bar.capacity / 100, bar.height)
            height: bar.height
            radius: height / 2
            color: bar.color
        }
    }

    Item {
        width: Math.min(bar.width, bar.cut - 1.5)
        height: bar.height
        clip: true
        Pill {}
    }
    Item {
        x: bar.cut + 1.5
        width: Math.max(0, bar.width - x)
        height: bar.height
        clip: true
        Pill { x: -parent.x }
    }
}
