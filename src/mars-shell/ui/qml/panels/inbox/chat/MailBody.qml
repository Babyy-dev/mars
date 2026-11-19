pragma ComponentBehavior: Bound
import QtQuick

Column {
    id: body

    required property var message
    required property ChatView chatView

    readonly property var mail: message.mail ?? ({})
    readonly property var attachments: mail.attachments ?? []
    readonly property real indent: chatView.narrow ? 0 : Tokens.mailFace + Tokens.pad
    readonly property string quote: mail.quote ?? ""
    readonly property bool quoteShown: chatView.mailFolds.partShown("quote", message.id ?? "")
    property bool quoteMade: quoteShown

    onQuoteShownChanged: if (quoteShown) quoteMade = true

    function linkUnder(from: Item, x: real, y: real): string {
        return said.linkUnder(from, x, y) || (quoted.item as ReadText)?.linkUnder(from, x, y) || ""
    }

    topPadding: Tokens.pad
    spacing: Tokens.pad

    ReadText {
        id: said
        x: body.indent
        width: body.width - x
        shown: body.mail.rich ?? ""
        rich: true
        onLinkActivated: link => body.chatView.openLink(body.message, link)
    }
    Column {
        x: body.indent
        width: body.width - x
        visible: body.quote !== ""
        PillButton {
            text: "•••"
            tip: body.quoteShown ? "Hide trimmed content" : "Show trimmed content"
            onClicked: body.chatView.mailFolds.showPart("quote", body.message.id ?? "", !body.quoteShown)
        }
        Loader {
            id: quoted
            width: parent.width
            visible: body.quoteShown
            active: body.quoteMade
            sourceComponent: ReadText {
                topPadding: Tokens.pad
                shown: body.quote
                rich: true
                onLinkActivated: link => body.chatView.openLink(body.message, link)
            }
        }
    }
    Flow {
        id: files
        visible: body.attachments.length > 0
        x: body.indent
        width: body.width - x
        spacing: Tokens.gap
        Repeater {
            model: body.attachments
            MailAttachment {
                required property var modelData
                attachment: modelData
                message: body.message
                chatView: body.chatView
                width: Math.min(Tokens.mailAttachmentWidth, files.width)
            }
        }
    }
}
