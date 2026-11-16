pragma ComponentBehavior: Bound
import QtQuick

Item {
    id: panel

    required property ChatView chatView
    property bool shown: false
    property var info: ({})
    property bool loading: false
    property string failed
    property int asking: 0
    property string linkSaid: "Copy it, to share"

    readonly property var known: Object.assign({ name: chatView.chat.name ?? "", picture: chatView.chat.picture ?? "",
                                                 group: chatView.group }, info)

    width: Tokens.detailsWidth
    visible: shown || card.moving

    function open(): void {
        shown = true
        card.enter()
        load()
    }
    function close(): bool {
        if (!shown)
            return false
        shown = false
        card.leave()
        chatView.focusField()
        return true
    }
    function load(): void {
        asking += 1
        const mine = asking
        info = {}
        failed = ""
        loading = true
        Core.call("inbox.chat_info", chatView.args({}), (ok, answer) => {
            if (mine !== panel.asking)
                return
            Core.logged("inbox: chat_info")(ok, answer)
            panel.loading = false
            if (ok)
                panel.info = answer
            else
                panel.failed = `Couldn't get the details: ${answer.msg ?? ""}`
        })
    }
    function change(verb: string, extra: var): void { chatView.act(verb, extra, () => panel.load()) }
    function copyLink(): void {
        linkSaid = "Asking for it…"
        chatView.act("invite_link", {}, answer => {
            panel.chatView.copy(answer.link ?? "")
            panel.linkSaid = "Copied"
            linkReset.restart()
        })
    }

    Timer { id: linkReset; interval: Tokens.copiedMs; onTriggered: panel.linkSaid = "Copy it, to share" }
    Menu { id: detailsMenu }

    Presence {
        id: card
        width: panel.width
        height: panel.height
        origin: Qt.point(1, Tokens.detailsOriginY)
        shrink: Tokens.detailsShrink
        Glass {
            width: card.width - Tokens.pad
            height: card.height - Tokens.pad - Tokens.cardPad
            y: Tokens.pad
            corner: Tokens.card
            ground: Tokens.stickyAlpha
            Column {
                width: parent.width
                height: parent.height
                Item {
                    width: parent.width
                    height: Tokens.navHeight
                    Txt {
                        x: Tokens.cardPad
                        height: parent.height
                        role: "title"
                        text: "Details"
                    }
                    Button {
                        id: close
                        anchors.right: parent.right
                        anchors.rightMargin: Tokens.pad
                        anchors.verticalCenter: parent.verticalCenter
                        kind: "icon"
                        glyph: Tokens.glyphClose
                        activeFocusOnTab: false
                        onClicked: panel.close()
                        HoverHandler { onHoveredChanged: hovered ? Tip.hover(close, "Close (Escape)") : Tip.leave(close) }
                    }
                }
                ScrollBox {
                    width: parent.width
                    height: parent.height - Tokens.navHeight
                    maxHeight: height
                    DetailsBody {
                        x: Tokens.cardPad
                        width: parent.width - 2 * Tokens.cardPad
                        details: panel
                        menu: detailsMenu
                    }
                }
            }
        }
    }
}
