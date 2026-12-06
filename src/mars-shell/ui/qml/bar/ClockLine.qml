pragma ComponentBehavior: Bound
import QtQuick

Row {
    id: line

    property bool timeHidden: false

    spacing: Tokens.controlGap

    Txt {
        height: line.height
        size: Tokens.barText
        text: Clock.format("%a %-d %b", Clock.minute)
    }
    Txt {
        height: line.height
        size: Tokens.barText
        num: true
        text: Format.barClock(Clock.minute)
        opacity: line.timeHidden ? 0 : 1
    }
}
