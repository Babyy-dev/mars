pragma ComponentBehavior: Bound
import QtQuick

InsetCard {
    id: card

    required property var message
    required property ChatView chatView

    readonly property var people: (message.contacts ?? []).length > 0 ? message.contacts : [{ name: message.title ?? "" }]

    mine: !!message.me
    implicitWidth: Math.min(chatView.wordsWidth, column.implicitWidth + 2 * pad)
    implicitHeight: column.implicitHeight + 2 * pad

    Column {
        id: column
        width: parent.width
        Repeater {
            model: card.people
            delegate: Row {
                id: person
                required property var modelData
                width: column.width
                spacing: Tokens.pad
                topPadding: Tokens.chatMarkGap
                bottomPadding: Tokens.chatMarkGap
                Avatar {
                    size: Tokens.messageContactFace
                    name: person.modelData.name || person.modelData.number || ""
                }
                Column {
                    anchors.verticalCenter: parent.verticalCenter
                    width: person.width - x - (messageButton.visible ? messageButton.width + person.spacing : 0)
                    Txt {
                        width: parent.width
                        role: "strong"
                        text: person.modelData.name || person.modelData.number || "Contact"
                        elide: Text.ElideRight
                    }
                    Txt {
                        visible: (person.modelData.number ?? "") !== ""
                        role: "sub"
                        num: true
                        text: person.modelData.number ?? ""
                    }
                }
                PillButton {
                    id: messageButton
                    visible: (person.modelData.chat ?? "") !== ""
                    anchors.verticalCenter: parent.verticalCenter
                    text: "Message"
                    onClicked: card.chatView.openChat(person.modelData.chat, person.modelData.name)
                }
            }
        }
    }
}
