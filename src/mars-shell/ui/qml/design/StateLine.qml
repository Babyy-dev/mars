pragma ComponentBehavior: Bound
import QtQuick

Row {
    id: line
    property string dot: ""
    property string word
    readonly property int dotSize: 7
    readonly property int dotGap: 7
    spacing: dot === "" ? Tokens.controlGap : dotGap

    Spinner {
        visible: line.dot === ""
        spinning: visible
        anchors.verticalCenter: parent.verticalCenter
    }
    Rectangle {
        visible: line.dot !== ""
        anchors.verticalCenter: parent.verticalCenter
        width: line.dotSize
        height: line.dotSize
        radius: width / 2
        color: line.dot === "on" ? Theme.accent : line.dot === "attention" ? Theme.orange
             : line.dot === "alert" ? Theme.red : Theme.alpha(Theme.fg, Tokens.quietAlpha)
    }
    Txt { role: "sub"; text: line.word; anchors.verticalCenter: parent.verticalCenter }
}
