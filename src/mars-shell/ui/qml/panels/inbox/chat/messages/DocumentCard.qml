pragma ComponentBehavior: Bound
import QtQuick

InsetCard {
    id: card

    required property var message
    required property ChatView chatView

    readonly property bool paged: (message.thumb ?? "") !== ""
    readonly property real progress: message.progress ?? -1

    mine: !!message.me
    clickable: true
    tip: (message.media ?? "") !== "" ? "Open it"
       : progress >= 0 ? "Open it once it's downloaded"
       : "Fetch and open it"
    onClicked: chatView.fetch(message)
    implicitWidth: Math.max(Tokens.documentWidth, Math.min(chatView.wordsWidth, row.implicitWidth + 2 * pad))
    implicitHeight: row.implicitHeight + 2 * pad

    Row {
        id: row
        width: parent.width
        spacing: Tokens.pad
        Image {
            id: page
            visible: card.paged
            anchors.verticalCenter: parent.verticalCenter
            width: visible ? Tokens.documentPage : 0
            height: visible ? Math.min(Tokens.documentPageMax, Math.round(width * implicitHeight / Math.max(1, implicitWidth))) : 0
            source: card.paged ? "file://" + card.message.thumb : ""
            fillMode: Image.PreserveAspectCrop
        }
        Item {
            id: glyphSlot
            visible: !card.paged
            anchors.verticalCenter: parent.verticalCenter
            width: Tokens.documentPage
            height: Tokens.documentPage
            Glyph {
                anchors.centerIn: parent
                visible: !fetchMark.stoppable
                text: card.chatView.documentGlyph(card.message.doc_kind ?? "")
                font.pixelSize: Tokens.messageDocGlyph
                color: Theme.alpha(Theme.fg, Tokens.glyphAlpha)
            }
        }
        CardWords {
            anchors.verticalCenter: parent.verticalCenter
            width: row.width - x
            title: card.message.title || "Document"
            description: [card.message.doc_line ?? "", card.message.doc_size ? Format.bytes(card.message.doc_size) : ""].filter(part => part !== "").join(" · ")
        }
    }
    MediaMark {
        id: fetchMark
        readonly property Item lead: card.paged ? page : glyphSlot
        visible: fetchMark.stoppable
        width: Tokens.documentPage
        height: width
        x: fetchMark.lead.x + (fetchMark.lead.width - fetchMark.width) / 2
        anchors.verticalCenter: row.verticalCenter
        progress: card.progress
        onStopAsked: card.chatView.stopFetch(card.message)
    }
}
