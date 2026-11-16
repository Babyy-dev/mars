pragma ComponentBehavior: Bound
import QtQuick

Item {
    id: quote

    property string text
    readonly property real barWidth: 2
    readonly property real barAlpha: 0.3
    readonly property real padY: 3
    readonly property real padX: 8
    readonly property real above: 1
    readonly property real below: 4

    implicitWidth: words.implicitWidth + barWidth + padX * 2
    implicitHeight: words.implicitHeight + 2 * padY + above + below

    Rectangle {
        y: quote.above
        width: quote.barWidth
        height: quote.height - quote.above - quote.below
        radius: quote.barWidth
        color: Theme.alpha(Theme.fg, quote.barAlpha)
    }
    Txt {
        id: words
        role: "sub"
        x: quote.barWidth + quote.padX
        y: quote.above + quote.padY
        width: quote.width - x - quote.padX
        text: quote.text
        elide: Text.ElideRight
        maximumLineCount: 1
    }
}
