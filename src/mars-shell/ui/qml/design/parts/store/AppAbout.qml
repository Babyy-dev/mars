pragma ComponentBehavior: Bound
import QtQuick

Column {
    id: about

    required property var paragraphs
    property bool opened: false
    readonly property int closedLines: 4
    readonly property real lineHeight: words.lineCount > 0 ? words.implicitHeight / words.lineCount : 0

    visible: paragraphs.length > 0
    spacing: Tokens.controlGap

    Grow {
        width: about.width

        Item {
            width: about.width
            height: about.opened ? words.implicitHeight : Math.min(words.implicitHeight, about.lineHeight * about.closedLines)
            clip: true

            Txt {
                id: words
                width: parent.width
                role: "body"
                wrapMode: Text.Wrap
                text: about.paragraphs.join("\n\n")
            }
        }
    }

    Button {
        visible: !about.opened && words.lineCount > about.closedLines
        kind: "link"
        text: "More"
        onClicked: about.opened = true
    }
}
