pragma ComponentBehavior: Bound
import QtQuick

Text {
    property bool mono: false
    color: Theme.fg
    font.family: mono ? Tokens.fontMono : Tokens.fontText
    font.pixelSize: 13
    renderType: Text.QtRendering
    verticalAlignment: Text.AlignVCenter
    textFormat: Text.PlainText
}
