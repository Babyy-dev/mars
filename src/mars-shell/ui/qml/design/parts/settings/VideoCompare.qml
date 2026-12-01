pragma ComponentBehavior: Bound
import QtQuick

Item {
    id: compare

    required property string source
    property string before
    property string after
    property alias split: divider.split
    readonly property bool showing: feed.showing

    DarkStage {
        anchors.fill: parent
        Concentric.minimum: Tokens.control
    }
    VideoFeed {
        id: feed
        anchors.fill: parent
        source: compare.source
        fill: true
        Concentric.minimum: Tokens.control
        radius: Concentric.largest
        split: divider.width > 0 ? divider.splitX / divider.width : divider.split
    }
    CompareDivider {
        id: divider
        anchors.fill: parent
        visible: feed.showing
        before: compare.before
        after: compare.after
    }
    RoundedBox {
        anchors.fill: parent
        Concentric.minimum: Tokens.control
        color: "transparent"
        border.width: 1
        border.color: Theme.alpha(Theme.fg, Tokens.divider)
    }
}
