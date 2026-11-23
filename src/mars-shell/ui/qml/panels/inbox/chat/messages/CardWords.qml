pragma ComponentBehavior: Bound
import QtQuick

Column {
    id: words

    property string title
    property string description
    property string site
    property bool numbers: false

    Txt {
        width: words.width
        role: "strong"
        text: words.title
        wrapMode: Text.WrapAtWordBoundaryOrAnywhere
        maximumLineCount: Tokens.historyLines
        elide: Text.ElideRight
    }
    Txt {
        visible: words.description !== ""
        width: words.width
        role: "sub"
        num: words.numbers
        text: words.description
        wrapMode: Text.WrapAtWordBoundaryOrAnywhere
        maximumLineCount: Tokens.historyLines
        elide: Text.ElideRight
    }
    Txt {
        visible: words.site !== ""
        width: words.width
        role: "caption"
        topPadding: Tokens.messageRunGap
        text: words.site
        elide: Text.ElideRight
    }
}
