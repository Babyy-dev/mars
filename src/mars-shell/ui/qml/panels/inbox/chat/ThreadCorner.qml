pragma ComponentBehavior: Bound
import QtQuick

Column {
    id: corner

    required property ThreadList thread
    property bool mentioned: false
    property bool loading: false
    signal mentionAsked()

    readonly property bool downShown: !loading && thread.landed && (thread.far || (downShownBefore && !thread.stuck))
    property bool downShownBefore: false
    property bool downEverShown: false

    Component.onCompleted: down.leave()

    spacing: Tokens.gap
    bottomPadding: Tokens.messageCornerBelow

    onDownShownChanged: {
        downShownBefore = downShown
        downEverShown = downEverShown || downShown
        downShown ? down.enter() : down.leave()
    }

    FloatButton {
        visible: corner.mentioned && !corner.thread.stuck
        anchors.horizontalCenter: parent.horizontalCenter
        text: "@"
        accent: true
        tip: "Where you are mentioned"
        onClicked: corner.mentionAsked()
    }
    Presence {
        id: down
        visible: corner.downShown || (corner.downEverShown && moving)
        anchors.horizontalCenter: parent.horizontalCenter
        origin: Qt.point(0.5, 1)
        lift: Tokens.gap
        shrink: Tokens.cornerShrink
        FloatButton {
            glyph: Tokens.glyphDown
            count: corner.thread.unseen
            tip: "Latest messages"
            onClicked: corner.thread.toLatest()
        }
    }
}
