pragma ComponentBehavior: Bound
import QtQuick

InboxPage {
    id: page

    signal picked(string service, string chatId, string messageId, real ts)

    title: "Starred messages"
    verb: "inbox.starred"
    emptyText: "Nothing starred yet. Star a message from its menu (…) and it's kept here."

    ScrollBox {
        width: parent.width
        height: parent.height
        maxHeight: height
        Repeater {
            model: page.rows
            delegate: ListRow {
                id: hit
                required property var modelData
                padX: Tokens.pad
                onClicked: page.picked(modelData.service, modelData.chat, modelData.id, modelData.ts ?? 0)
                Column {
                    width: parent.width
                    Item {
                        width: parent.width
                        height: chatName.implicitHeight
                        Txt {
                            id: chatName
                            width: parent.width - when.width - Tokens.pad
                            role: "strong"
                            text: hit.modelData.chat_name ?? ""
                            size: Tokens.secondary
                            elide: Text.ElideRight
                        }
                        Txt {
                            id: when
                            anchors.right: parent.right
                            role: "caption"
                            num: true
                            text: hit.modelData.when ?? ""
                        }
                    }
                    Txt {
                        width: parent.width
                        topPadding: Tokens.messageRunGap
                        text: hit.modelData.words ?? ""
                        size: Tokens.secondary
                        wrapMode: Text.WrapAtWordBoundaryOrAnywhere
                        maximumLineCount: Tokens.historyLines
                        elide: Text.ElideRight
                    }
                }
            }
        }
    }
}
