pragma ComponentBehavior: Bound
import QtQuick

Column {
    id: body

    required property var message
    required property ChatView chatView

    readonly property var mail: message.mail ?? ({})
    readonly property var attachments: mail.attachments ?? []
    readonly property real indent: chatView.narrow ? 0 : Tokens.mailFace + Tokens.pad

    topPadding: Tokens.pad
    spacing: Tokens.pad

    ReadText {
        x: body.indent
        width: body.width - x
        shown: body.mail.rich ?? ""
        rich: true
        onLinkActivated: link => body.chatView.openLink(body.message, link)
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
