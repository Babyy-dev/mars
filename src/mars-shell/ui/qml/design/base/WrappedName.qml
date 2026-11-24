pragma ComponentBehavior: Bound
import QtQuick

Txt {
    id: shown

    property string name
    property int lines: 2
    readonly property real wrapLoss: 0.6
    readonly property bool fitsWhole: whole.lineCount <= lines

    wrapMode: Text.WrapAtWordBoundaryOrAnywhere
    maximumLineCount: lines
    elide: Text.ElideRight
    text: fitsWhole ? name : cut.elidedText

    Text {
        id: whole
        visible: false
        width: shown.width
        font: shown.font
        wrapMode: shown.wrapMode
        textFormat: Text.PlainText
        text: shown.name
    }
    TextMetrics {
        id: cut
        font: shown.font
        elide: Qt.ElideMiddle
        elideWidth: Math.max(0, shown.width * (shown.lines - shown.wrapLoss))
        text: shown.name
    }
}
