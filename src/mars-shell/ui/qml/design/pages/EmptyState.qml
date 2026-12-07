pragma ComponentBehavior: Bound
import QtQuick

Column {
    id: empty
    property string glyph
    property string heading
    property string text
    property string tone: "empty"
    property Component picture: null
    property alias actions: actionRow.data
    readonly property bool failed: tone === "danger"
    readonly property string shownGlyph: glyph !== "" ? glyph : failed ? Tokens.glyphError : ""
    readonly property bool pictured: glyph !== "" || picture !== null
    width: parent ? parent.width : implicitWidth
    topPadding: pictured ? Tokens.emptyAbove : Tokens.emptyInline
    bottomPadding: pictured ? Tokens.emptyAbove : Tokens.emptyInline
    spacing: Tokens.controlGap
    Glyph {
        visible: empty.picture === null && empty.shownGlyph !== ""
        anchors.horizontalCenter: parent.horizontalCenter
        text: empty.shownGlyph
        font.pixelSize: Tokens.glyphVacant
        color: Theme.alpha(empty.failed ? Theme.red : Theme.fg, Tokens.quietAlpha)
    }
    Loader {
        sourceComponent: empty.picture
        active: empty.picture !== null
        anchors.horizontalCenter: parent.horizontalCenter
    }
    Txt {
        visible: empty.heading !== ""
        width: parent.width - 2 * Tokens.rowInset
        anchors.horizontalCenter: parent.horizontalCenter
        horizontalAlignment: Text.AlignHCenter
        wrapMode: Text.Wrap
        role: "headline"
        text: empty.heading
    }
    Txt {
        width: parent.width - 2 * Tokens.rowInset
        anchors.horizontalCenter: parent.horizontalCenter
        horizontalAlignment: Text.AlignHCenter
        wrapMode: Text.Wrap
        role: empty.failed ? "danger" : "meta"
        text: empty.text
    }
    Row {
        id: actionRow
        visible: children.length > 0
        anchors.horizontalCenter: parent.horizontalCenter
        topPadding: Tokens.gap
        spacing: Tokens.gap
    }
}
