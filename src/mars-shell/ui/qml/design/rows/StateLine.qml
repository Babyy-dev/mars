pragma ComponentBehavior: Bound
import QtQuick

Row {
    id: line
    property string dot: ""
    property string word
    readonly property int dotGap: 7
    spacing: dot === "" ? Tokens.controlGap : dotGap

    Spinner {
        visible: line.dot === ""
        spinning: visible
        anchors.verticalCenter: parent.verticalCenter
    }
    StateDot {
        visible: line.dot !== ""
        anchors.verticalCenter: parent.verticalCenter
        tone: line.dot
    }
    Txt { role: "sub"; text: line.word; anchors.verticalCenter: parent.verticalCenter }
}
