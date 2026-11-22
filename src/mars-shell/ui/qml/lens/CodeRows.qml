pragma ComponentBehavior: Bound
import QtQuick

Column {
    id: part

    required property Lens lens
    readonly property var codes: lens.selection ? lens.selection.codes : []
    readonly property int sectionAbove: 12
    readonly property int titleSide: 4

    visible: codes.length > 0
    topPadding: sectionAbove
    spacing: 4

    Repeater {
        model: part.codes
        Row {
            id: row
            required property var modelData
            x: part.titleSide
            width: part.width - 2 * part.titleSide
            spacing: 10
            Glyph { id: mark; text: Tokens.glyphQr; anchors.verticalCenter: parent.verticalCenter }
            Txt {
                anchors.verticalCenter: parent.verticalCenter
                width: row.width - mark.width - copy.width - (open.visible ? open.width + row.spacing : 0) - 2 * row.spacing
                text: row.modelData.text
                elide: Text.ElideMiddle
            }
            PillButton {
                id: open
                anchors.verticalCenter: parent.verticalCenter
                visible: row.modelData.link
                glyph: Tokens.glyphEarth
                text: "Open"
                onClicked: part.lens.act("open:" + row.modelData.text)
            }
            PillButton {
                id: copy
                anchors.verticalCenter: parent.verticalCenter
                glyph: Tokens.glyphCopy
                text: "Copy"
                onClicked: part.lens.act("copy:" + row.modelData.text)
            }
        }
    }
}
