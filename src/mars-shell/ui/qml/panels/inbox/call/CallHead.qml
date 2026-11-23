pragma ComponentBehavior: Bound
import QtQuick

Fade {
    id: head

    property string name
    property string line

    height: words.implicitHeight

    Column {
        id: words
        width: head.width
        spacing: Tokens.callNameGap
        StageLabel { width: parent.width; role: "title"; text: head.name }
        StageLabel { width: parent.width; role: "sub"; quiet: true; num: true; text: head.line }
    }
}
