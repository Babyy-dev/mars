pragma ComponentBehavior: Bound
import QtQuick

Rectangle {
    id: keycap

    property string text
    readonly property int padX: 5

    implicitWidth: label.implicitWidth + 2 * padX
    implicitHeight: label.implicitHeight
    radius: Tokens.small
    color: Theme.alpha(Theme.fg, Tokens.fill)

    Txt {
        id: label
        anchors.centerIn: parent
        text: keycap.text
        mono: true
        font.pixelSize: Tokens.caption
        color: Theme.alpha(Theme.fg, Tokens.secondaryAlpha)
    }
}
