pragma ComponentBehavior: Bound
import QtQuick

Item {
    id: label

    required property string text
    property bool filled: false
    property bool strong: false
    property real strength: 1
    readonly property int pillHeight: 22
    readonly property int pillLeast: 44
    readonly property int pillRoom: 30
    readonly property real quiet: 0.6
    readonly property real loud: 0.9

    width: 0
    height: 0

    RoundedBox {
        visible: label.filled
        anchors.centerIn: parent
        width: Math.max(words.implicitWidth + label.pillRoom, label.pillLeast)
        height: label.pillHeight
        radius: label.pillHeight / 2
        color: Theme.alpha(Theme.fg, label.strength)
    }
    Text {
        id: words
        anchors.centerIn: parent
        text: label.text
        font.family: Tokens.isGlyph(label.text) ? Tokens.glyphFamily(label.text) : Tokens.fontMono
        font.pixelSize: Tokens.body
        font.weight: Tokens.weight
        renderType: Text.QtRendering
        color: label.filled ? Theme.alpha(Theme.bg, label.strength)
                            : Theme.alpha(Theme.fg, (label.strong ? label.loud : label.quiet) * label.strength)
    }
}
