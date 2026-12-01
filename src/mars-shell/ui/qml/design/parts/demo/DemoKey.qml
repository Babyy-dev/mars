pragma ComponentBehavior: Bound
import QtQuick

Item {
    id: key

    required property string text
    required property bool down

    readonly property string glyph: Tokens.keycapGlyph(text)
    readonly property real size: 34
    readonly property real padX: 11
    readonly property real travel: 2
    readonly property real corner: 8
    readonly property real litFill: 0.22
    readonly property real litEdge: 0.55

    implicitWidth: Math.max(size, label.implicitWidth + 2 * padX)
    implicitHeight: size + travel

    Spring { id: press; feel: Feels.press; target: key.down ? 1 : 0 }
    Spring { id: lit; feel: Feels.fade; target: key.down ? 1 : 0 }

    RoundedBox {
        y: key.travel
        width: key.width
        height: key.size
        radius: key.corner
        color: Theme.alpha(Theme.fg, Tokens.selected)
    }
    RoundedBox {
        y: key.travel * press.value
        width: key.width
        height: key.size
        radius: key.corner
        color: Qt.tint(Theme.alpha(Theme.fg, Tokens.fill), Theme.alpha(Theme.accent, key.litFill * lit.value))
        border.width: 1
        border.color: Qt.tint(Theme.alpha(Theme.fg, Tokens.divider), Theme.alpha(Theme.accent, key.litEdge * lit.value))

        Row {
            id: label
            anchors.centerIn: parent
            spacing: Tokens.iconGap
            Glyph {
                visible: key.glyph !== ""
                anchors.verticalCenter: parent.verticalCenter
                text: key.glyph
                font.pixelSize: Tokens.body
                color: Qt.tint(Theme.fg, Theme.alpha(Theme.accent, lit.value))
            }
            Txt {
                anchors.verticalCenter: parent.verticalCenter
                text: key.text
                role: "strong"
                color: Qt.tint(Theme.fg, Theme.alpha(Theme.accent, lit.value))
            }
        }
    }
}
