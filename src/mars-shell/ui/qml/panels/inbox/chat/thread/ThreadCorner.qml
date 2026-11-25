pragma ComponentBehavior: Bound
import QtQuick

Column {
    id: corner

    required property ThreadList thread
    property bool mentioned: false
    property bool loading: false
    signal mentionAsked()

    property bool downShown: false
    property bool downEverShown: false

    function judgeDown(): void {
        downShown = !loading && thread.landed && (thread.far || (downShown && !thread.stuck))
    }

    Component.onCompleted: {
        down.leave(null)
        judgeDown()
    }
    onLoadingChanged: judgeDown()

    spacing: Tokens.gap
    bottomPadding: Tokens.messageCornerInset

    onDownShownChanged: {
        downEverShown = downEverShown || downShown
        downShown ? down.enter() : down.leave(null)
    }

    Connections {
        target: corner.thread
        function onFarChanged(): void { corner.judgeDown() }
        function onStuckChanged(): void { corner.judgeDown() }
        function onLandedChanged(): void { corner.judgeDown() }
    }
    FloatButton {
        visible: corner.mentioned && !corner.thread.stuck
        anchors.right: parent.right
        text: "@"
        accent: true
        tip: "Where you are mentioned"
        onClicked: corner.mentionAsked()
    }
    Presence {
        id: down
        visible: corner.downShown || (corner.downEverShown && moving)
        anchors.right: parent.right
        origin: Qt.point(1, 1)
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
