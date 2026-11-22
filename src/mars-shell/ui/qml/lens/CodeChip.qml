pragma ComponentBehavior: Bound
import QtQuick

Appear {
    id: chip

    required property Lens lens
    required property var code
    required property rect around
    readonly property int edge: 16
    readonly property int apart: 18
    readonly property int footRoom: 110
    readonly property int widestChars: 34
    readonly property int leadPad: 14
    readonly property int inset: 4
    readonly property bool fitsBelow: around.y + around.height + apart + height < lens.height - footRoom

    x: Math.min(Math.max(around.x + around.width / 2 - width / 2, edge), lens.width - width - edge)
    y: Math.max(edge, fitsBelow ? around.y + around.height + apart : around.y - apart - height)
    origin: Qt.point(0.5, 0)
    lift: -6
    shrink: 0.92

    Glass {
        pill: true
        packed: true
        inset: chip.inset
        Row {
            spacing: 8
            leftPadding: chip.leadPad - chip.inset
            Glyph { text: Tokens.glyphQr; anchors.verticalCenter: parent.verticalCenter }
            Txt {
                id: content
                anchors.verticalCenter: parent.verticalCenter
                text: chip.code.text
                width: Math.min(implicitWidth, measure.advanceWidth)
                elide: Text.ElideMiddle
                TextMetrics { id: measure; font: content.font; text: "0".repeat(chip.widestChars) }
            }
            Button {
                visible: chip.code.link
                rounded: true
                glyph: Tokens.glyphEarth
                text: "Open"
                onClicked: chip.lens.act("open:" + chip.code.text)
            }
            Button {
                rounded: true
                glyph: Tokens.glyphCopy
                text: "Copy"
                onClicked: chip.lens.act("copy:" + chip.code.text)
            }
        }
    }
}
