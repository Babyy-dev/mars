pragma ComponentBehavior: Bound
import QtQuick

Grow {
    id: line

    property bool shown: false
    property string glyph
    property string text
    property real above: 0

    open: shown
    width: parent ? parent.width : implicitWidth

    Spring { id: alpha; feel: Feels.fade; target: line.shown ? 1 : 0 }
    Component.onCompleted: alpha.jump(alpha.target)

    Item {
        width: line.width
        height: line.above + words.implicitHeight
        opacity: alpha.value
        Row {
            y: line.above
            spacing: Tokens.gap
            Glyph {
                anchors.verticalCenter: parent.verticalCenter
                font.pixelSize: Tokens.secondary
                text: line.glyph
            }
            Txt {
                id: words
                anchors.verticalCenter: parent.verticalCenter
                role: "sub"
                text: line.text
            }
        }
    }
}
