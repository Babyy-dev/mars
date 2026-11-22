pragma ComponentBehavior: Bound
import QtQuick

InsetCard {
    id: card

    required property var message
    required property ChatView chatView

    readonly property bool paged: (message.thumb ?? "") !== ""

    mine: !!message.me
    clickable: true
    tip: (message.media ?? "") !== "" ? "Open it" : "Fetch and open it"
    onClicked: chatView.fetch(message)
    implicitWidth: Math.max(Tokens.documentWidth, Math.min(chatView.wordsWidth, row.implicitWidth + 2 * pad))
    implicitHeight: row.implicitHeight + 2 * pad

    Row {
        id: row
        width: parent.width
        spacing: Tokens.pad
        Image {
            visible: card.paged
            anchors.verticalCenter: parent.verticalCenter
            width: visible ? Tokens.documentPage : 0
            height: visible ? Math.min(Tokens.documentPageMax, Math.round(width * implicitHeight / Math.max(1, implicitWidth))) : 0
            source: card.paged ? "file://" + card.message.thumb : ""
            fillMode: Image.PreserveAspectCrop
        }
        Glyph {
            visible: !card.paged
            anchors.verticalCenter: parent.verticalCenter
            text: card.chatView.documentGlyph(card.message.doc_kind ?? "")
            font.pixelSize: Tokens.messageDocGlyph
            color: Theme.alpha(Theme.fg, Tokens.glyphAlpha)
        }
        CardWords {
            anchors.verticalCenter: parent.verticalCenter
            width: row.width - x
            title: card.message.title || "Document"
            description: [card.message.doc_line ?? "", card.message.doc_size ? Format.bytes(card.message.doc_size) : ""].filter(part => part !== "").join(" · ")
        }
    }
}
