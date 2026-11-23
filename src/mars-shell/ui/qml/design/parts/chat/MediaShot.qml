pragma ComponentBehavior: Bound
import QtQuick

Item {
    id: shot

    property string source
    property string thumb
    property string loopFile
    property bool sticker: false
    property bool playMark: false
    property string badge
    property string progress
    property string more
    property bool clickable: true
    property bool moving: false
    signal clicked()

    readonly property real reach: 6
    readonly property real above: 2
    readonly property real below: 4
    readonly property real groundAlpha: 0.06
    readonly property real thumbShare: 0.25
    readonly property real markSize: 46
    readonly property real markGlyph: 22
    readonly property real markAlpha: 0.45
    readonly property real progressText: 13
    readonly property real badgeMargin: 6
    readonly property real badgePadX: 7
    readonly property real badgePadY: 1
    readonly property real badgeAlpha: 0.5
    readonly property real moreText: 26
    readonly property bool shown: full.status === Image.Ready
    readonly property bool animatedFile: /\.gif$/i.test(source)

    Rectangle {
        anchors.fill: parent
        radius: Tokens.control
        visible: !shot.sticker && !shot.shown
        color: Theme.alpha(Theme.fg, shot.groundAlpha)
    }
    Image {
        anchors.fill: parent
        visible: shot.sticker && !shot.shown && shot.thumb !== ""
        source: visible ? "file://" + shot.thumb : ""
        fillMode: Image.PreserveAspectFit
        asynchronous: true
        smooth: true
    }
    RoundImage {
        anchors.fill: parent
        visible: !shot.sticker && !shot.shown && shot.thumb !== ""
        source: visible ? "file://" + shot.thumb : ""
    }
    AnimatedImage {
        id: full
        anchors.fill: parent
        visible: shot.sticker
        source: shot.source !== "" && shot.sticker ? "file://" + shot.source : ""
        fillMode: Image.PreserveAspectFit
        playing: shot.moving && visible
        asynchronous: true
        smooth: true
    }
    RoundImage {
        anchors.fill: parent
        visible: !shot.sticker && shot.source !== ""
        source: visible ? "file://" + shot.source : ""
        animated: shot.animatedFile
        playing: shot.moving
    }
    VideoFeed {
        anchors.fill: parent
        visible: shot.loopFile !== ""
        source: shot.loopFile
        paused: !shot.moving
        fill: true
        radius: Tokens.control
    }
    Rectangle {
        visible: shot.playMark || shot.progress !== ""
        anchors.centerIn: parent
        width: shot.markSize
        height: shot.markSize
        radius: width / 2
        color: Qt.rgba(0, 0, 0, shot.markAlpha)
        Glyph {
            anchors.centerIn: parent
            visible: shot.progress === ""
            text: Tokens.glyphPlay
            color: "white"
            font.pixelSize: shot.markGlyph
        }
        Txt {
            anchors.centerIn: parent
            visible: shot.progress !== ""
            num: true
            text: shot.progress
            color: "white"
            size: shot.progressText
            font.weight: Font.DemiBold
        }
    }
    Rectangle {
        visible: shot.badge !== ""
        x: shot.badgeMargin
        y: shot.height - height - shot.badgeMargin
        width: badgeWords.implicitWidth + 2 * shot.badgePadX
        height: badgeWords.implicitHeight + 2 * shot.badgePadY
        radius: height / 2
        color: Qt.rgba(0, 0, 0, shot.badgeAlpha)
        Txt {
            id: badgeWords
            anchors.centerIn: parent
            role: "caption"
            num: true
            text: shot.badge
            color: "white"
        }
    }
    Rectangle {
        visible: shot.more !== ""
        anchors.fill: parent
        radius: Tokens.control
        color: Qt.rgba(0, 0, 0, shot.markAlpha)
        Txt {
            anchors.centerIn: parent
            text: shot.more
            color: "white"
            size: shot.moreText
            font.weight: Font.DemiBold
        }
    }
    HoverHandler {
        enabled: shot.clickable
        cursorShape: Qt.PointingHandCursor
    }
    TapHandler {
        enabled: shot.clickable
        gesturePolicy: TapHandler.ReleaseWithinBounds
        onTapped: shot.clicked()
    }
}
