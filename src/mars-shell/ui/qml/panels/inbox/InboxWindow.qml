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
    readonly property var drafts: pane.thread.drafts
    property string found: ""
    property var newMail: ({ service: "", chat: "" })
    readonly property var shownView: (overview.views ?? []).find(line => line !== null && line.view === view) ?? ({})
    readonly property bool finding: found !== "" && !archived && !shownChats.name.endsWith(`/find/${found}`)

    readonly property string chatsMode: archived ? "/archived"
                                      : found !== "" ? `/find/${found}`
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
        const third = asked[2] ?? ""
        const repliesTo = asked[3] ?? ""
        if (third === "replies" && repliesTo !== "")
            pane.thread.openRepliesIn(asked[1], repliesTo)
        else if (third !== "" && third !== "replies")
            pane.thread.view(third)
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
        side.closeMenus()
        if (chosen)
            closeChat()
        archived = false
        query = ""
        found = ""
        searchTimer.stop()
        gone()
    }
    function typed(text: string): void {
        searchText = text.trim()
        found = ""
        searchTimer.restart()
    }
    function findEverywhere(): void {
        if (!shownView.finds || archived || searchText === "")
            return
        searchTimer.stop()
        query = searchText
        found = searchText
        limit = Tokens.inboxPage
    }
    function switchTo(next: string): void {
        view = next
        found = ""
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
        if (chat.kind === "mail-draft") {
            openNewMail(chat.service, chat.chat)
            return
        }
        chosen = { service: chat.service, chat: chat.chat }
        page = "thread"
        pane.thread.focusField()
    }
    function openNewMail(service: string, chat: string): void {
        if (page === "compose")
            page = "nothing"
        chosen = null
        newMailDraft.begin(service, chat, true)
        newMail = { service: service, chat: chat }
        page = "compose"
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
                pane.head.callFailed(reply.msg ?? reply.code ?? "")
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
        } else if (chosen && pane.thread.stepBack()) {
            return true
        } else if (chosen) {
            closeChat()
        } else if (archived) {
            showArchived(false)
        } else if ((page === "starred" || page === "accounts" || page === "compose") && anyConnected) {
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
    MailDraft { id: newMailDraft }
    onPageChanged: if (page !== "compose") newMailDraft.begin("", "", false)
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
                pane.thread.openFind()
                event.accepted = true
            } else if (event.key === Qt.Key_N && (event.modifiers & Qt.ControlModifier) && inbox.shownView.compose) {
                inbox.openNewMail(inbox.view, "")
                event.accepted = true
            }
        }

        InboxSide {
            id: side
            host: inbox
            width: Tokens.inboxSide
            height: parent.height
        }

        InboxPane {
            id: pane
            host: inbox
            mailDraft: newMailDraft
            viewerHost: keys
            x: side.width
            width: parent.width - x
            height: parent.height
        }

        StatusViewer { id: statusViewer; anchors.fill: parent; onAddAsked: inbox.postStatus() }
        StatusComposer { id: statusComposer; anchors.fill: parent }
    }
}
