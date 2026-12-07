pragma ComponentBehavior: Bound
import QtQuick

FocusScope {
    id: conversation

    required property string service
    required property string chatId
    property bool narrow: false
    property bool compact: narrow
    property string parentId: ""
    property ChatView host: null
    property Item viewerHost: null
    property Component appBar: null
    property Component appFooter: null
    readonly property string about: inReplies ? "" : chatState.about ?? ""
    readonly property alias drafts: composer.drafts
    readonly property alias threadRows: rowsSource
    signal closed()
    signal chatPicked(string service, string chatId)
    signal photoPicked(string messageId)
    signal messagePicked(string service, string chatId, string messageId, real ts)

    readonly property string key: service !== "" && chatId !== "" ? `${service}/${chatId}` : ""
    readonly property bool inReplies: parentId !== ""
    readonly property ChatView opener: host ?? conversation
    readonly property string place: inReplies && key !== "" ? `${key}/${parentId}` : key
    readonly property var chatState: stateTopic.data
    readonly property var pageState: inReplies ? repliesState.data : chatState
    readonly property var chat: chatState.chat ?? ({})
    readonly property bool group: !!chat.group
    readonly property bool mail: chat.kind === "mail"
    readonly property bool repliesOffered: !!chatState.replies
    readonly property bool listedElsewhere: ["threads", "activity", "scheduled"].includes(chat.kind)
    readonly property bool readOnly: !!chatState.readonly
    readonly property bool writable: !listedElsewhere && appFooter === null && !readOnly
    readonly property var pins: inReplies ? [] : chatState.pins ?? []
    readonly property real wordsWidth: compact ? Tokens.messageWordsNarrow : Tokens.messageWords
    readonly property real pictureWidth: compact ? Tokens.messagePictureNarrow : Tokens.messagePicture
    readonly property bool attended: visible && Window.active
    readonly property bool moving: attended && !viewer.shown && !camera.shown
    readonly property rect sight: Qt.rect(0, threadList.view.contentY, threadList.view.width, threadList.view.height)
    readonly property bool arrivalsShown: threadList.landed && threadList.stuck && attended
    readonly property alias messageMenu: messageMenu
    readonly property alias mailFolds: folds
    readonly property alias playingId: voice.messageId
    readonly property alias playerPlaying: voice.playing
    readonly property alias playedShare: voice.share
    property bool selecting: false
    property var selected: ({})
    property string doneId: ""
    property string doneWords: ""
    readonly property int selectedCount: Object.keys(selected).length

    function focusField(): void { composer.focusField() }
    function followEnd(): void { threadList.follow() }
    function openFind(): void { if (key !== "" && !inReplies) find.open() }
    function stepBack(): bool {
        if (selecting) {
            clearSelecting()
            return true
        }
        if (camera.close())
            return true
        if (details.shown)
            return details.close()
        if (replies.shown)
            return replies.close()
        if (find.visible)
            return find.close()
        return forward.close() || composer.stepBack()
    }
    function leave(): void {
        if (host)
            host.closeReplies()
        else
            closed()
    }
    function closeReplies(): bool { return replies.close() }
    function openCamera(): void { camera.open() }
    function seek(messageId: string, ts: real): void { seeker.start(messageId, ts) }
    function toggleDetails(): void {
        if (details.shown) {
            details.close()
            return
        }
        replies.close()
        details.open()
    }
    function openReplies(message: var): void {
        if (inReplies) {
            focusField()
            return
        }
        if (message.opens) {
            openListed(message)
            return
        }
        openRepliesIn(chatId, message.parent || message.id)
    }
    function openRepliesIn(chat: string, parentId: string): void {
        details.close()
        replies.open(chat, parentId)
    }
    function openListed(message: var): void {
        const opens = message.opens
        if (opens.parent) {
            openRepliesIn(opens.chat, opens.parent)
        } else {
            opener.messagePicked(service, opens.chat, opens.message, message.ts ?? 0)
        }
    }
    function view(messageId: string): void {
        if (narrow)
            opener.photoPicked(messageId)
        else
            viewer.openAt(messageId)
    }

    function args(extra: var): var { return Object.assign({ service: service, chat: chatId }, extra) }
    function inPlace(extra: var): var { return inReplies ? Object.assign({ parent: parentId }, extra) : extra }
    function placeArgs(extra: var): var { return args(inPlace(extra)) }
    function act(verb: string, extra: var, then: var, settled: var): void {
        Core.call(`inbox.${verb}`, placeArgs(extra), (ok, answer) => {
            if (settled)
                settled()
            if (!ok) {
                Core.logged(`inbox: ${verb}`)(ok, answer)
                if (answer.code !== "canceled")
                    complain(answer.msg ?? "")
                return
            }
            if (then)
                then(answer)
        })
    }
    function complain(why: string): void { composer.say(why.charAt(0).toUpperCase() + why.slice(1)) }
    function copy(text: string): void {
        Core.call("clipboard.copy", { text: text }, Core.logged("inbox: copy"))
        composer.say("Copied")
    }
    function react(messageId: string, emoji: string): void { act("react", { message: messageId, emoji: emoji }, null, null) }
    function askReactors(message: var, then: var): void {
        Core.call("inbox.call_method", { service: service, method: "Reactors", args: [chatId, message.id] }, (ok, answer) => {
            then(ok ? answer.result ?? [] : null)
        })
    }
    function vote(message: var, options: var): void { act("vote", { message: message.id, options: options }, null, null) }
    function press(message: var, row: int, column: int): void {
        act("press", { message: message.id, row: row, column: column }, answer => {
            if (answer.answer)
                complain(answer.answer)
        }, null)
    }
    function reply(message: var): void { composer.replyTo(message, false) }
    function replyAll(message: var): void { composer.replyTo(message, true) }
    function openOriginal(message: var): void { act("original", { message: message.id }, null, null) }
    function openAttachment(message: var, index: int, settled: var): void {
        act("attachment", { message: message.id, index: index }, null, settled)
    }
    function edit(message: var): void { composer.edit(message) }
    function sendAgain(message: var): void { act("send_again", { message: message.id }, null, null) }
    function dropUnsent(message: var): void { act("drop_unsent", { message: message.id }, null, null) }
    function forwardMessage(message: var): void {
        forward.ask("Forward to", false, to => act("forward", { message: message.id, to: to.chat },
                                                    () => complain(`Forwarded to ${to.name}`), null))
    }
    function selectable(message: var): bool {
        const id = message.id ?? ""
        return !listedElsewhere && !mail && !inReplies && !narrow && !message.opens
            && !["notice", "deleted"].includes(message.kind ?? "text")
            && !id.startsWith("sending-") && !id.startsWith("call-")
    }
    function startSelecting(message: var): void {
        selected = {}
        selecting = true
        toggleSelected(message)
    }
    function toggleSelected(message: var): void {
        if (!selectable(message))
            return
        const next = Object.assign({}, selected)
        if (next[message.id])
            delete next[message.id]
        else
            next[message.id] = true
        selected = next
    }
    function clearSelecting(): void {
        selecting = false
        selected = {}
    }
    function selectedRows(): var {
        const rows = threadRows.rows
        const count = rows ? rows.count : 0
        const out = []
        for (let i = 0; i < count; ++i) {
            const row = rows.get(i)
            if (row && row.type === "msg" && selected[row.id])
                out.push(row, ...(row.grid ?? []))
        }
        return out
    }
    function selectedAllDeletableByAll(): bool {
        const rows = selectedRows()
        const now = Date.now() / 1000
        return rows.length > 0 && rows.every(row => row.me && now < (row.delete_until ?? 0))
    }
    function selectedAllStarred(): bool {
        const rows = selectedRows()
        return rows.length > 0 && rows.every(row => row.starred)
    }
    function forwardSelected(): void {
        const rows = selectedRows()
        if (rows.length === 0)
            return
        forward.ask("Forward to", false, to => {
            rows.forEach(row => act("forward", { message: row.id, to: to.chat }, null, null))
            complain(`Forwarded to ${to.name}`)
            clearSelecting()
        })
    }
    function copySelected(): void {
        const rows = selectedRows()
        if (rows.length === 0)
            return
        const line = row => {
            const when = Format.dateTime(new Date((row.ts ?? 0) * 1000))
            const who = row.me ? "You" : row.who ?? row.name ?? ""
            const body = row.text ?? ""
            return who !== "" ? `[${when}] ${who}: ${body}` : `[${when}] ${body}`
        }
        copy(rows.filter(row => (row.text ?? "") !== "").map(line).join("\n"))
        clearSelecting()
    }
    function starSelected(): void {
        const rows = selectedRows()
        if (rows.length === 0)
            return
        const starred = !selectedAllStarred()
        rows.forEach(row => act("star", { message: row.id, starred: starred }, null, null))
        clearSelecting()
    }
    function deleteSelected(everyone: bool): void {
        const rows = selectedRows()
        rows.forEach(row => act("delete", { message: row.id, everyone: everyone }, null, null))
        clearSelecting()
    }
    function shareContact(): void {
        forward.ask("Share a contact", true, person => act("send_contact", { person: person.chat }, null, null))
    }
    function copyMedia(message: var): void {
        const copied = path => {
            if (path === "") {
                complain("Couldn't copy it")
                return
            }
            Core.call("fileops.clip", { paths: [path] }, (ok, reply) => {
                if (ok) {
                    Shell.offerFiles(reply.types, path)
                    showDone(message.id, "Copied")
                } else {
                    complain("Couldn't copy it")
                }
            })
        }
        if (message.media)
            copied(message.media)
        else
            act("fetch", { message: message.id, for: "copy" }, answer => copied(answer.path ?? ""), null)
    }
    function showDone(messageId: string, words: string): void {
        doneId = messageId
        doneWords = words
        doneFade.restart()
    }
    function stampOf(message: var): string { return message.id === doneId ? doneWords : message.stamp ?? "" }
    function fetch(message: var): void { act("fetch", { message: message.id, open: true }, null, null) }
    function stopFetch(message: var): void { act("cancel_fetch", { message: message.id }, null, null) }
    function saveAs(message: var): void {
        act("save_as", { message: message.id }, answer => {
            if (answer.path)
                showDone(message.id, "Saved")
        }, null)
    }
    function openLink(message: var, link: string): void {
        if (link.startsWith("mention:"))
            openMention(message, Number(link.slice("mention:".length)))
        else
            Launch.call("spawn.open", { uri: link }, Core.logged("inbox: open a link"))
    }
    function openMention(message: var, index: int): void {
        const ids = message.mention_ids ?? []
        if (index < ids.length && ids[index])
            opener.chatPicked(service, ids[index])
    }
    function openChat(id: string): void { opener.chatPicked(service, id) }
    function inkOf(message: var): color {
        return message.hue === undefined ? Theme.alpha(Theme.fg, Tokens.secondaryAlpha)
                                         : Theme.mix(Theme.fg, Tokens.memberHues[message.hue % Tokens.memberHueCount], Tokens.memberHueMix)
    }
    function kindGlyph(kind: string): string { return glyphs.kinds[kind] ?? "" }
    function documentGlyph(kind: string): string { return glyphs.documents[kind] ?? glyphs.documents.file }
    function fetchable(kind: string): bool { return ["image", "sticker", "video", "voice", "audio", "document"].includes(kind) }
    function pictureSize(message: var): size { return places.of(message, pictureWidth) }
    function halfInSight(item: Item, seen: rect): bool {
        const top = item.mapToItem(threadList.view.contentItem, 0, 0).y
        const shown = Math.min(top + item.height, seen.y + seen.height) - Math.max(top, seen.y)
        return shown >= item.height / 2
    }
    function play(message: var): void { voice.toggle(message) }
    function voiceLength(message: var): string {
        return voice.messageId === message.id && voice.duration > 0 ? voice.remaining : message.length_seconds ? Format.clock(message.length_seconds) : ""
    }

    onPlaceChanged: {
        attendTold = false
        clearSelecting()
        composer.switchTo(place)
        threadList.reset()
        folds.forget()
        find.close()
        details.close()
        replies.close()
        forward.close()
        camera.close()
        voice.stop()
    }
    onAttendedChanged: tellAttended()
    Connections {
        target: threadList
        function onStuckChanged() { conversation.tellAttended() }
        function onOlderWanted() { conversation.loadOlder() }
    }
    property bool attendTold: false
    function tellAttendedOnce(): void {
        if (pageState.loading === false && !attendTold)
            tellAttended()
    }
    function tellAttended(): void {
        if (!stateTopic.ready || pageState.loading !== false || chat.id !== chatId)
            return
        attendTold = true
        Core.call("inbox.attend", placeArgs({ attended: attended, bottom: threadList.stuck }), Core.logged("inbox: attend"))
    }
    function loadOlder(): void {
        if (pageState.more && !pageState.loading)
            Core.call("inbox.more", placeArgs({}), Core.logged("inbox: more"))
    }

    Keys.onPressed: event => {
        if (event.key === Qt.Key_F && (event.modifiers & Qt.ControlModifier)) {
            openFind()
            event.accepted = true
        } else if (event.key === Qt.Key_Escape) {
            if (!stepBack())
                leave()
            event.accepted = true
        }
    }

    Topic {
        id: stateTopic
        name: conversation.key !== "" ? `inbox.chat/${conversation.key}` : ""
        onChanged: conversation.tellAttendedOnce()
    }
    Topic {
        id: repliesState
        name: conversation.inReplies && conversation.key !== "" ? `inbox.replies_head/${conversation.place}` : ""
        onChanged: conversation.tellAttendedOnce()
    }
    Topic {
        id: rowsSource
        name: conversation.key === "" ? ""
            : conversation.inReplies ? `inbox.replies/${conversation.place}` : `inbox.thread/${conversation.key}`
    }

    Timer { id: doneFade; interval: Tokens.doneNoteMs; onTriggered: conversation.doneId = "" }
    MessageGlyphs { id: glyphs }
    PicturePlace { id: places }
    VoicePlayer { id: voice; chatView: conversation }
    ThreadSeeker { id: seeker; chatView: conversation; thread: threadList; rowsTopic: rowsSource }
    MessageMenu { id: messageMenu; chatView: conversation }
    MailFolds { id: folds; rowsTopic: rowsSource }

    Column {
        id: column
        width: conversation.width
        height: conversation.height
        FindBar {
            id: find
            width: column.width
            chatView: conversation
            onPicked: (messageId, ts) => conversation.seek(messageId, ts)
        }
        ThreadPins {
            width: column.width
            pins: conversation.pins
            onPicked: (messageId) => conversation.seek(messageId, 0)
        }
        Loader {
            width: column.width
            active: conversation.appBar !== null
            sourceComponent: conversation.appBar
        }
        Item {
            width: column.width
            height: column.height - y - below.height
            ThreadList {
                id: threadList
                objectName: "chat.thread"
                anchors.fill: parent
                chatView: conversation
                rowsTopic: rowsSource
            }
            ThreadCorner {
                anchors.right: parent.right
                anchors.rightMargin: Tokens.messageCornerInset
                anchors.bottom: parent.bottom
                thread: threadList
                mentioned: !conversation.inReplies && !!conversation.chat.mentioned
                loading: !!conversation.pageState.loading
                onMentionAsked: seeker.toMention()
            }
        }
        Column {
            id: below
            width: column.width
            ForwardPicker {
                id: forward
                width: below.width
                chatView: conversation
            }
            Composer {
                id: composer
                visible: conversation.writable && !conversation.selecting
                width: below.width
                chatView: conversation
                attachable: !conversation.narrow
                focus: true
            }
            SelectBar {
                visible: conversation.selecting
                width: below.width
                chatView: conversation
            }
            Loader {
                width: below.width
                active: conversation.appFooter !== null
                sourceComponent: conversation.appFooter
            }
            Txt {
                visible: conversation.readOnly && !conversation.listedElsewhere
                width: below.width
                padding: Tokens.pad
                role: "caption"
                horizontalAlignment: Text.AlignHCenter
                text: "Only admins can post here"
            }
        }
    }

    ThreadDetails {
        id: details
        anchors.right: parent.right
        height: parent.height
        chatView: conversation
    }
    RepliesPane {
        id: replies
        anchors.right: parent.right
        height: parent.height
        chatView: conversation
    }
    MediaViewer {
        id: viewer
        covered: conversation.viewerHost ?? conversation
        chatView: conversation
        rowsTopic: rowsSource
    }
    ComposeCamera {
        id: camera
        covered: conversation.viewerHost ?? conversation
        chatView: conversation
        onTaken: path => composer.attach(path)
    }
}
