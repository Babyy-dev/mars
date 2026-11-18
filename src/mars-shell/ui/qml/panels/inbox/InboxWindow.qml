pragma ComponentBehavior: Bound
import QtQuick

AppWindow {
    id: inbox
    name: "messages"
    title: "Inbox"
    implicitWidth: Tokens.inboxWindowWidth
    implicitHeight: Tokens.inboxWindowHeight

    readonly property bool isOpen: shown
    signal gone()
    onShownChanged: shown ? opened() : forget()

    readonly property var overview: overviewTopic.data
    readonly property var services: servicesTopic.list
    readonly property bool anyConnected: services.some(service => service.state === "connected")
    readonly property RowModel rows: shownChats.rows
    readonly property bool hasMore: shownChats.list.some(row => row.type === "more")
    readonly property var hiddenInAll: (overview.views ?? []).filter(line => line !== null && line.in_all === false).map(line => line.view)
    readonly property var statusServices: (overview.status_services ?? []).filter(service => view === "all" ? hiddenInAll.indexOf(service) < 0 : view === service)
    readonly property bool statusShown: statusServices.length > 0
    readonly property var statusPeople: statusTopic.list.filter(person => statusServices.indexOf(person.service) >= 0)

    property string view: "all"
    property bool archived: false
    property string query: ""
    property string searchText: ""
    property int limit: Tokens.inboxPage
    property int folder: 0
    property var chosen: null
    property string page: "nothing"
    property bool placed: false
    readonly property var drafts: thread.drafts

    readonly property string chatsMode: archived ? "/archived"
                                      : query !== "" ? `/search/${query}`
                                      : folder !== 0 ? `/folder/${folder}` : ""

    function followServices(): void {
        const named = new Set(services.map(service => service.name))
        if (view !== "you" && view !== "all" && !named.has(view))
            switchTo("all")
        if (chosen && !named.has(chosen.service))
            showAccounts()
    }
    onServicesChanged: {
        followServices()
        placeFirstPage()
    }
    onOverviewChanged: placeFirstPage()

    function open(words: var): void {
        const asked = words ? Array.from(words) : []
        if (shown)
            raise()
        shown = true
        Shell.setShown(name, true)
        if (asked.length >= 2)
            pick({ service: asked[0], chat: asked[1] })
        if (asked.length >= 3 && asked[2] !== "")
            thread.view(asked[2])
    }
    function opened(): void {
        side.clearSearch()
        limit = Tokens.inboxPage
        placed = false
        placeFirstPage()
    }
    function placeFirstPage(): void {
        if (placed || !servicesTopic.ready || !overviewTopic.ready)
            return
        placed = true
        if (page !== "thread")
            page = anyConnected && !overview.accounts_first ? "nothing" : "accounts"
    }
    function forget(): void {
        if (chosen)
            closeChat()
        archived = false
        query = ""
        searchTimer.stop()
        gone()
    }
    function typed(text: string): void {
        searchText = text.trim()
        searchTimer.restart()
    }
    function switchTo(next: string): void {
        view = next
        folder = 0
        archived = false
        limit = Tokens.inboxPage
    }
    function showAsked(): void {
        if (chatsTopic.name === "" || chatsTopic.ready)
            shownChats.name = chatsTopic.name
    }
    function showMore(): void {
        if (chatsTopic.ready)
            limit += Tokens.inboxPage
    }
    function showArchived(on: bool): void {
        archived = on
        limit = Tokens.inboxPage
    }
    function pick(chat: var): void {
        chosen = { service: chat.service, chat: chat.chat }
        page = "thread"
        thread.focusField()
    }
    function closeChat(): void {
        chosen = null
        page = "nothing"
    }
    function showAccounts(): void {
        chosen = null
        page = "accounts"
    }
    function showStarred(): void {
        chosen = null
        page = "starred"
    }
    function openStatus(person: var): void { statusViewer.show(statusPeople, person) }
    function postStatus(): void {
        if (statusServices.length)
            statusComposer.show(statusServices[0])
    }
    function startCall(video: bool): void {
        if (!chosen)
            return
        Core.call("inbox.call_start", { service: chosen.service, chat: chosen.chat, video: video }, (ok, reply) => {
            if (!ok)
                head.callFailed(reply.msg ?? reply.code ?? "")
        })
    }
    function zoomText(by: int): void {
        const steps = by === 0 ? 0 : Math.round((keys.TextZoom.factor - 1) / Tokens.textZoomStep) + by
        keys.TextZoom.factor = 1 + Math.max(-Tokens.textZoomStepsDown, Math.min(Tokens.textZoomStepsUp, steps)) * Tokens.textZoomStep
    }
    function zoomStepOf(key: int): var {
        return key === Qt.Key_Plus || key === Qt.Key_Equal ? 1
             : key === Qt.Key_Minus || key === Qt.Key_Underscore ? -1
             : key === Qt.Key_0 ? 0
             : null
    }
    function stepBack(): bool {
        if (!archived && searchText !== "") {
            side.clearSearch()
        } else if (chosen && thread.stepBack()) {
            return true
        } else if (chosen) {
            closeChat()
        } else if (archived) {
            showArchived(false)
        } else if ((page === "starred" || page === "accounts") && anyConnected) {
            page = "nothing"
        } else {
            close()
        }
        return true
    }

    Timer {
        id: searchTimer
        interval: Tokens.inboxSearchSettleMs
        onTriggered: {
            inbox.query = inbox.searchText
            inbox.limit = Tokens.inboxPage
        }
    }
    Topic { id: overviewTopic; name: "inbox.overview" }
    Topic { id: servicesTopic; name: "inbox.services" }
    Topic {
        id: chatsTopic
        name: inbox.shown ? `inbox.chats/${inbox.view}/${inbox.limit}${inbox.chatsMode}` : ""
        onChanged: inbox.showAsked()
        onListChanged: inbox.showAsked()
    }
    Topic { id: shownChats }
    Topic { id: statusTopic; name: inbox.shown && inbox.statusShown ? "inbox.status" : "" }
    Topic { id: chosenState; name: inbox.chosen ? `inbox.chat/${inbox.chosen.service}/${inbox.chosen.chat}` : "" }

    FocusScope {
        id: keys
        objectName: "inbox.keys"
        width: inbox.width
        height: inbox.height
        focus: true
        Keys.onPressed: event => {
            if (statusComposer.visible || statusViewer.visible)
                return
            const zoomStep = event.modifiers & Qt.ControlModifier ? inbox.zoomStepOf(event.key) : null
            if (zoomStep !== null) {
                inbox.zoomText(zoomStep)
                event.accepted = true
            } else if (event.key === Qt.Key_Escape) {
                event.accepted = inbox.stepBack()
            } else if (event.key === Qt.Key_F && (event.modifiers & Qt.ControlModifier) && inbox.chosen) {
                thread.openFind()
                event.accepted = true
            }
        }

        InboxSide {
            id: side
            host: inbox
            width: Tokens.inboxSide
            height: parent.height
        }

        Item {
            id: pane
            x: side.width
            width: parent.width - x
            height: parent.height

            Fade {
                current: inbox.page === "thread"
                anchors.fill: parent
                ThreadHead {
                    id: head
                    x: Tokens.inboxPaneX
                    y: Tokens.inboxPaneTop
                    width: parent.width - 2 * Tokens.inboxPaneX
                    chatState: chosenState.data
                    about: thread.about
                    account: (inbox.overview.views ?? []).find(view => view && inbox.chosen && view.view === inbox.chosen.service) ?? ({})
                    onCallAsked: video => inbox.startCall(video)
                    onFindAsked: thread.openFind()
                    onDetailsAsked: thread.toggleDetails()
                }
                ChatView {
                    id: thread
                    clip: true
                    x: Tokens.inboxPaneX
                    y: head.y + head.height
                    width: parent.width - 2 * Tokens.inboxPaneX
                    height: parent.height - y - Tokens.inboxPaneBottom
                    service: inbox.chosen ? inbox.chosen.service : ""
                    chatId: inbox.chosen ? inbox.chosen.chat : ""
                    viewerHost: keys
                    onClosed: inbox.closeChat()
                    onChatPicked: (service, chatId) => inbox.pick({ service: service, chat: chatId })
                }
            }
            Fade {
                current: inbox.page === "nothing"
                anchors.fill: parent
                EmptyState {
                    anchors.verticalCenter: parent.verticalCenter
                    glyph: Tokens.glyphInbox
                    text: "Pick a chat"
                }
            }
            Fade {
                current: inbox.page === "starred"
                anchors.fill: parent
                Loader {
                    anchors.fill: parent
                    anchors.leftMargin: Tokens.inboxPaneX
                    anchors.rightMargin: Tokens.inboxPaneX
                    anchors.topMargin: Tokens.inboxPaneTop
                    anchors.bottomMargin: Tokens.inboxPaneBottom
                    active: inbox.page === "starred"
                    sourceComponent: StarredPage {
                        onPicked: (service, chatId, messageId, ts) => {
                            inbox.pick({ service: service, chat: chatId })
                            thread.seek(messageId, ts)
                        }
                    }
                }
            }
            Fade {
                current: inbox.page === "accounts"
                anchors.fill: parent
                AccountsPage {
                    anchors.fill: parent
                    shown: inbox.shown && inbox.page === "accounts"
                    onLinked: inbox.page = "nothing"
                }
            }
        }

        StatusViewer { id: statusViewer; anchors.fill: parent; onAddAsked: inbox.postStatus() }
        StatusComposer { id: statusComposer; anchors.fill: parent }
    }
}
