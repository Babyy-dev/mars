pragma ComponentBehavior: Bound
import QtQuick

Item {
    id: page

    property var rows: []
    property bool loading: false
    property string failed
    signal picked(string service, string chatId, string messageId, real ts)

    function load(): void {
        loading = true
        failed = ""
        Core.call("inbox.starred", {}, (ok, answer) => {
            Core.logged("inbox: starred")(ok, answer)
            page.loading = false
            page.rows = ok ? answer.rows ?? [] : []
            page.failed = ok ? "" : answer.msg ?? ""
        })
    }

    Component.onCompleted: load()

    Txt {
        id: title
        role: "title"
        text: "Starred messages"
        leftPadding: Tokens.messageGap
        bottomPadding: Tokens.pad
    }
    ScrollBox {
        y: title.height
        width: page.width
        height: page.height - y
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
                            font.pixelSize: Tokens.secondary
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
                        font.pixelSize: Tokens.secondary
                        wrapMode: Text.WrapAtWordBoundaryOrAnywhere
                        maximumLineCount: Tokens.historyLines
                        elide: Text.ElideRight
                    }
                }
            }
        }
    }
    Txt {
        visible: !page.loading && page.rows.length === 0
        anchors.centerIn: parent
        width: page.width - 2 * Tokens.cardPad
        role: "sub"
        text: page.failed !== "" ? page.failed : "Nothing starred yet. Star a message from its menu (…) and it's kept here."
        horizontalAlignment: Text.AlignHCenter
        wrapMode: Text.Wrap
    }
}
