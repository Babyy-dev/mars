pragma ComponentBehavior: Bound
import QtQuick

Column {
    id: stage

    property int touches: 0
    property int done: 0
    property string phase: ""
    property bool reading: false
    property string heading
    property string message
    default property alias actions: actionRow.data
    property alias naming: namingBox.data
    readonly property bool failed: phase === "failed"
    readonly property bool namingOpen: phase === "naming"
    readonly property alias share: ring.litShare

    function settle(): void {
        ring.settle()
    }
    function touched(good: bool): void {
        if (good)
            ring.good()
        else
            ring.bad()
    }

    width: parent ? parent.width : implicitWidth
    topPadding: Tokens.stageAbove
    bottomPadding: Tokens.groupGap

    PrintRing {
        id: ring
        anchors.horizontalCenter: parent.horizontalCenter
        size: Tokens.printEnrol
        touches: stage.touches
        done: stage.done
        phase: stage.phase
        reading: stage.reading
    }
    Item { width: 1; height: Tokens.stageTextAbove }
    Txt {
        width: stage.width
        horizontalAlignment: Text.AlignHCenter
        wrapMode: Text.Wrap
        role: "headline"
        text: stage.heading
        color: Tokens.tone(stage.failed ? "danger" : "", Theme.fg)
    }
    Item { width: 1; height: Tokens.gap }
    SwappedLine {
        anchors.horizontalCenter: parent.horizontalCenter
        width: Math.min(stage.width, Tokens.stageTextWidth)
        horizontalAlignment: Text.AlignHCenter
        wrapMode: Text.Wrap
        role: "sub"
        words: stage.message
    }
    Grow {
        anchors.horizontalCenter: parent.horizontalCenter
        width: Math.min(stage.width, Tokens.stageTextWidth)
        open: stage.namingOpen
        Column {
            id: namingBox
            width: parent.width
            topPadding: Tokens.stageActionsAbove
            opacity: namingAlpha.value
        }
    }
    Spring { id: namingAlpha; feel: Feels.fade; target: stage.namingOpen ? 1 : 0 }
    Item { width: 1; height: Tokens.stageActionsAbove }
    Row {
        id: actionRow
        anchors.horizontalCenter: parent.horizontalCenter
        spacing: Tokens.gap
    }
}
