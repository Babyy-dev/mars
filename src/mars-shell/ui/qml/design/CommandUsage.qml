pragma ComponentBehavior: Bound
import QtQuick

Item {
    id: usage

    property string code
    property string description
    property bool copied: false
    signal copy()

    implicitHeight: Math.max(words.implicitHeight, button.implicitHeight)

    Column {
        id: words
        width: usage.width - button.width - Tokens.controlGap
        anchors.verticalCenter: parent.verticalCenter
        spacing: Tokens.usageLineGap
        Txt {
            width: parent.width
            mono: true
            wrapMode: Text.Wrap
            textFormat: Text.PlainText
            text: usage.code
        }
        Txt {
            width: parent.width
            visible: text !== ""
            role: "sub"
            wrapMode: Text.Wrap
            textFormat: Text.PlainText
            text: usage.description
        }
    }
    GlyphButton {
        id: button
        anchors.right: parent.right
        anchors.verticalCenter: parent.verticalCenter
        glyph: usage.copied ? Tokens.glyphCopied : Tokens.glyphCopy
        tip: usage.copied ? "Copied" : "Copy"
        onClicked: {
            usage.copy()
            usage.copied = true
            reset.restart()
            button.pop()
        }
    }
    Timer {
        id: reset
        interval: Tokens.copiedMs
        onTriggered: usage.copied = false
    }
}
