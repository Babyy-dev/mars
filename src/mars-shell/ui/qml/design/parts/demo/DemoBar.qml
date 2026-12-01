pragma ComponentBehavior: Bound
import QtQuick

Item {
    id: bar

    required property int workspace
    required property var occupied
    property bool recording: false

    readonly property int workspaces: 5
    readonly property real dot: 4
    readonly property real margin: 2
    readonly property real extra: 18
    readonly property real edge: 6
    readonly property real gap: 3
    readonly property real chip: 3
    readonly property real logo: 6
    readonly property real date: 12
    readonly property real battery: 9
    readonly property int icons: 4
    readonly property real pitch: bar.dot + 2 * bar.margin
    readonly property real total: workspaces * pitch + extra
    readonly property real stripX: (width - total) / 2
    property int was: workspace

    function slotX(index: int, at: real): real {
        let x = stripX + margin
        for (let i = 0; i < index; i++)
            x += pitch + extra * Math.max(0, 1 - Math.abs(i - at))
        return x
    }
    function slotWidth(index: int, at: real): real {
        return dot + extra * Math.max(0, 1 - Math.abs(index - at))
    }

    onWorkspaceChanged: {
        const rightward = workspace > was
        rightEnd.feel = rightward ? Feels.lead : Feels.trail
        leftEnd.feel = rightward ? Feels.trail : Feels.lead
        leftEnd.target = slotX(workspace, workspace)
        rightEnd.target = slotX(workspace, workspace) + slotWidth(workspace, workspace)
        wide.target = workspace
        was = workspace
    }

    Spring { id: wide; feel: Feels.glide; target: bar.workspace }
    Spring { id: leftEnd; feel: Feels.lead; target: bar.slotX(bar.workspace, bar.workspace) }
    Spring { id: rightEnd; feel: Feels.lead; target: bar.slotX(bar.workspace, bar.workspace) + bar.slotWidth(bar.workspace, bar.workspace) }

    Rectangle {
        anchors.fill: parent
        color: Theme.bg
    }

    Row {
        x: bar.edge
        anchors.verticalCenter: parent.verticalCenter
        spacing: bar.gap
        SketchLine {
            anchors.verticalCenter: parent.verticalCenter
            length: bar.logo
            thick: bar.logo
            color: Theme.fg
        }
        SketchLine {
            anchors.verticalCenter: parent.verticalCenter
            length: bar.date
            thick: bar.chip
        }
        Txt {
            anchors.verticalCenter: parent.verticalCenter
            text: Qt.formatTime(new Date(), "hh:mm")
            num: true
            size: bar.height - 2 * bar.margin
            color: Theme.alpha(Theme.fg, Tokens.secondaryAlpha)
        }
    }

    Repeater {
        model: bar.workspaces
        SketchLine {
            required property int index
            x: bar.slotX(index, wide.value) + (bar.slotWidth(index, wide.value) - bar.dot) / 2
            anchors.verticalCenter: parent.verticalCenter
            length: bar.dot
            thick: bar.dot
            color: index === bar.workspace || bar.occupied.indexOf(index) >= 0 ? Theme.fg : Theme.alpha(Theme.fg, Tokens.tertiaryAlpha)
            Behavior on color { ColorAnimation { duration: Tokens.stateMs } }
        }
    }
    RoundedBox {
        id: pill
        readonly property real startX: Math.min(leftEnd.value, rightEnd.value) - bar.margin
        readonly property real endX: Math.max(leftEnd.value, rightEnd.value) + bar.margin
        x: startX
        width: endX - startX
        height: bar.dot + 2 * bar.margin
        anchors.verticalCenter: parent.verticalCenter
        radius: height / 2
        color: Theme.fg
        clip: true
        Repeater {
            model: bar.workspaces
            SketchLine {
                required property int index
                x: bar.slotX(index, wide.value) + (bar.slotWidth(index, wide.value) - bar.dot) / 2 - pill.x
                anchors.verticalCenter: parent.verticalCenter
                length: bar.dot
                thick: bar.dot
                color: Theme.bg
            }
        }
    }

    Row {
        anchors.right: parent.right
        anchors.rightMargin: bar.edge
        anchors.verticalCenter: parent.verticalCenter
        spacing: bar.gap
        SketchLine {
            visible: bar.recording
            anchors.verticalCenter: parent.verticalCenter
            length: bar.dot
            thick: bar.dot
            color: Theme.red
        }
        Repeater {
            model: bar.icons
            SketchLine {
                anchors.verticalCenter: parent.verticalCenter
                length: bar.dot
                thick: bar.dot
                color: Theme.alpha(Theme.fg, Tokens.secondaryAlpha)
            }
        }
        SketchLine {
            anchors.verticalCenter: parent.verticalCenter
            length: bar.battery
            thick: bar.chip
            color: Theme.alpha(Theme.fg, Tokens.secondaryAlpha)
        }
    }
}
