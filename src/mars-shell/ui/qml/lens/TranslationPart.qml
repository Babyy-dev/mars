pragma ComponentBehavior: Bound
import QtQuick

Column {
    id: part

    required property Lens lens
    readonly property var translation: lens.translation
    readonly property int sectionAbove: 12
    readonly property int titleSide: 4
    readonly property int titleBelow: 4

    visible: translation !== null
    topPadding: sectionAbove

    Item {
        width: part.width
        height: head.height + part.titleBelow
        Row {
            id: head
            x: part.titleSide
            width: part.width - 2 * part.titleSide
            spacing: 8
            Glyph { id: mark; text: Tokens.glyphTranslate; anchors.verticalCenter: parent.verticalCenter }
            Txt {
                anchors.verticalCenter: parent.verticalCenter
                width: head.width - mark.width - language.width - (copy.visible ? copy.width + head.spacing : 0) - 2 * head.spacing
                role: "meta"
                elide: Text.ElideRight
                text: part.translation ? part.translation.meta : ""
            }
            PillButton {
                id: language
                anchors.verticalCenter: parent.verticalCenter
                text: "→ " + part.lens.languageName
                tip: "Translate into… (click: next language, right-click: previous)"
                onClicked: part.lens.act("lang+")
                onSecondaryClicked: part.lens.act("lang-")
            }
            PillButton {
                id: copy
                anchors.verticalCenter: parent.verticalCenter
                visible: part.lens.translationText !== ""
                glyph: Tokens.glyphCopy
                text: "Copy"
                keycap: "⇧⏎"
                onClicked: part.lens.act("copy-translation")
            }
        }
    }

    Txt {
        x: part.titleSide
        width: part.width - 2 * part.titleSide
        visible: text !== ""
        topPadding: 2
        bottomPadding: 2
        wrapMode: Text.WrapAtWordBoundaryOrAnywhere
        role: !part.translation ? "" : part.translation.state === "failed" ? "danger" : part.translation.state === "same" ? "meta" : ""
        text: part.translation && part.translation.state !== "working" ? part.translation.text : ""
    }
}
