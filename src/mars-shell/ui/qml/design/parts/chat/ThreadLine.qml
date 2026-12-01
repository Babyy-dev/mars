pragma ComponentBehavior: Bound
import QtQuick

Item {
    id: line

    property string text
    property string kind: "day"
    property real maxWidth: width

    readonly property bool unread: kind === "unread"
    readonly property bool notice: kind === "notice"
    readonly property bool count: kind === "count"
    readonly property real dayAbove: 10
    readonly property real dayBelow: 6
    readonly property real unreadAbove: 12
    readonly property real unreadBelow: 8
    readonly property real unreadPadY: 4
    readonly property real unreadAlpha: 0.10
    readonly property real noticeAbove: 10
    readonly property real noticeBelow: 4
    readonly property real noticePadX: 12
    readonly property real noticePadY: 3
    readonly property real noticeAlpha: 0.05
    readonly property real above: unread ? unreadAbove : notice ? noticeAbove : dayAbove
    readonly property real below: unread ? unreadBelow : notice ? noticeBelow : dayBelow
    readonly property real padX: notice ? noticePadX : 0
    readonly property real padY: unread ? unreadPadY : notice ? noticePadY : 0

    implicitHeight: above + words.implicitHeight + 2 * padY + below

    RoundedBox {
        visible: line.kind !== "day" && !line.count
        x: line.unread ? 0 : (line.width - width) / 2
        y: line.above
        width: line.unread ? line.width : words.width + 2 * line.padX
        height: words.implicitHeight + 2 * line.padY
        radius: height / 2
        color: line.unread ? Theme.alpha(Theme.accent, line.unreadAlpha) : Theme.alpha(Theme.fg, line.noticeAlpha)
    }
    Txt {
        id: words
        role: line.unread ? "accent" : line.notice || line.count ? "sub" : "caption"
        x: line.count ? 0 : (line.width - width) / 2
        y: line.above + line.padY
        width: Math.min(implicitWidth, line.maxWidth - 2 * line.padX)
        text: line.text
        size: Tokens.caption
        font.weight: line.unread ? Font.DemiBold : Tokens.weight
        horizontalAlignment: line.count ? Text.AlignLeft : Text.AlignHCenter
        wrapMode: Text.Wrap
    }
    Hairline {
        visible: line.count
        x: words.width + Tokens.gap
        y: words.y + words.height / 2
        width: line.width - x
    }
}
