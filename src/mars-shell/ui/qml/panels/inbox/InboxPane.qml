pragma ComponentBehavior: Bound
import QtQuick

Item {
    id: pane

    required property InboxWindow host
    required property MailDraft mailDraft
    required property Item viewerHost
    readonly property alias thread: thread
    readonly property alias head: head
    readonly property var account: (host.overview.views ?? []).find(view => view && host.chosen && view.view === host.chosen.service) ?? ({})

    Topic { id: chosenState; name: pane.host.chosen ? `inbox.chat/${pane.host.chosen.service}/${pane.host.chosen.chat}` : "" }

    Fade {
        current: pane.host.page === "thread"
        anchors.fill: parent
        ThreadHead {
            id: head
            x: Tokens.inboxPaneX
            y: Tokens.inboxPaneTop
            width: parent.width - 2 * Tokens.inboxPaneX
            chatState: chosenState.data
            about: thread.about
            account: pane.account
            onCallAsked: video => pane.host.startCall(video)
            onFindAsked: thread.openFind()
            onDetailsAsked: thread.toggleDetails()
            onHuddleAsked: Core.call("inbox.huddle", { service: pane.host.chosen.service, chat: pane.host.chosen.chat }, (ok, answer) => {
                if (!ok)
                    head.fail(`Couldn't open the huddle: ${answer.msg ?? answer.code ?? ""}`)
            })
        }
        ChatView {
            id: thread
            clip: true
            x: Tokens.inboxPaneX
            y: head.y + head.height
            width: parent.width - 2 * Tokens.inboxPaneX
            height: parent.height - y - Tokens.inboxPaneBottom
            service: pane.host.chosen ? pane.host.chosen.service : ""
            chatId: pane.host.chosen ? pane.host.chosen.chat : ""
            viewerHost: pane.viewerHost
            onClosed: pane.host.closeChat()
            onChatPicked: (service, chatId) => pane.host.pick({ service: service, chat: chatId })
            onMessagePicked: (service, chatId, messageId, ts) => {
                pane.host.pick({ service: service, chat: chatId })
                thread.seek(messageId, ts)
            }
        }
    }
    Fade {
        current: pane.host.page === "nothing"
        anchors.fill: parent
        EmptyState {
            anchors.verticalCenter: parent.verticalCenter
            glyph: Tokens.glyphInbox
            text: "Pick a chat"
        }
    }
    Fade {
        current: pane.host.page === "starred"
        anchors.fill: parent
        Loader {
            anchors.fill: parent
            anchors.leftMargin: Tokens.inboxPaneX
            anchors.rightMargin: Tokens.inboxPaneX
            anchors.topMargin: Tokens.inboxPaneTop
            anchors.bottomMargin: Tokens.inboxPaneBottom
            active: pane.host.page === "starred"
            sourceComponent: StarredPage {
                onPicked: (service, chatId, messageId, ts) => {
                    pane.host.pick({ service: service, chat: chatId })
                    thread.seek(messageId, ts)
                }
            }
        }
    }
    Fade {
        current: pane.host.page === "compose"
        anchors.fill: parent
        Loader {
            anchors.fill: parent
            anchors.leftMargin: Tokens.inboxPaneX
            anchors.rightMargin: Tokens.inboxPaneX
            anchors.topMargin: Tokens.inboxPaneTop
            anchors.bottomMargin: Tokens.inboxPaneBottom
            active: pane.host.page === "compose"
            sourceComponent: NewMailPage {
                service: pane.host.newMail.service
                draftChat: pane.host.newMail.chat
                saver: pane.mailDraft
                onClosed: pane.host.closeChat()
                onSent: chat => chat !== "" ? pane.host.pick({ service: service, chat: chat }) : pane.host.closeChat()
            }
        }
    }
    Fade {
        current: pane.host.page === "browse"
        anchors.fill: parent
        Loader {
            anchors.fill: parent
            anchors.leftMargin: Tokens.inboxPaneX
            anchors.rightMargin: Tokens.inboxPaneX
            anchors.topMargin: Tokens.inboxPaneTop
            anchors.bottomMargin: Tokens.inboxPaneBottom
            active: pane.host.page === "browse"
            sourceComponent: BrowsePage {
                service: pane.host.pageService
                onJoined: chat => pane.host.pick({ service: service, chat: chat })
                onCreateAsked: pane.host.startNew("new_channel", service)
            }
        }
    }
    Fade {
        current: pane.host.page === "new_channel"
        anchors.fill: parent
        Loader {
            anchors.fill: parent
            anchors.leftMargin: Tokens.inboxPaneX
            anchors.rightMargin: Tokens.inboxPaneX
            anchors.topMargin: Tokens.inboxPaneTop
            anchors.bottomMargin: Tokens.inboxPaneBottom
            active: pane.host.page === "new_channel"
            sourceComponent: NewChannelPage {
                service: pane.host.pageService
                onClosed: pane.host.closeChat()
                onMade: chat => pane.host.pick({ service: service, chat: chat })
            }
        }
    }
    Fade {
        current: pane.host.page === "accounts"
        anchors.fill: parent
        AccountsPage {
            anchors.fill: parent
            shown: pane.host.shown && pane.host.page === "accounts"
            onLinked: pane.host.page = "nothing"
        }
    }
}
