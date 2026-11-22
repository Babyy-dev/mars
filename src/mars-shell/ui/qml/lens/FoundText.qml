pragma ComponentBehavior: Bound
import QtQuick

Column {
    id: part

    required property Lens lens
    property alias text: edit.text
    readonly property alias editor: edit
    readonly property var selection: lens.selection
    readonly property int sectionAbove: 12
    readonly property int titleSide: 4
    readonly property int titleBelow: 4

    topPadding: sectionAbove

    Item {
        width: part.width
        height: head.height + part.titleBelow
        Row {
            id: head
            x: part.titleSide
            spacing: 8
            Glyph { text: Tokens.glyphLanguage; anchors.verticalCenter: parent.verticalCenter }
            Txt {
                anchors.verticalCenter: parent.verticalCenter
                role: "meta"
                text: part.selection ? part.selection.meta : ""
            }
        }
    }

    PlainEdit {
        id: edit
        objectName: "lens.text"
        width: part.width
        visible: text !== ""
        onKeyPressed: event => part.lens.keys.pressed(event, true)
    }

    Txt {
        x: part.titleSide
        width: part.width - 2 * part.titleSide
        visible: edit.text === ""
        topPadding: 2
        bottomPadding: 2
        wrapMode: Text.Wrap
        role: part.selection && part.selection.failed ? "danger" : "meta"
        text: part.selection ? part.selection.empty : ""
    }
}
