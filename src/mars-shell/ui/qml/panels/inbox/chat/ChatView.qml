pragma ComponentBehavior: Bound
import QtQuick

FocusScope {
    id: conversation

    required property string service
    required property string chatId
    property bool narrow: false
    property Item viewerHost: null
    property Component appBar: null
    property Component appFooter: null
    readonly property string about: chatState.about ?? ""
    readonly property alias drafts: composer.drafts
    readonly property alias threadRows: rowsSource
    signal closed()
    signal chatPicked(string service, string chatId)
    signal photoPicked(string messageId)

    readonly property string key: service !== "" && chatId !== "" ? `${service}/${chatId}` : ""
    readonly property var chatState: stateTopic.data
    readonly property var chat: chatState.chat ?? ({})
    readonly property bool group: !!chat.group
    readonly property bool mail: chat.kind === "mail"
    readonly property var pins: chatState.pins ?? []
    readonly property real wordsWidth: narrow ? Tokens.messageWordsNarrow : Tokens.messageWords
    readonly property real pictureWidth: narrow ? Tokens.messagePictureNarrow : Tokens.messagePicture
    readonly property bool attended: visible && Window.active
    readonly property bool moving: attended && !viewer.shown
    readonly property rect sight: Qt.rect(0, threadList.view.contentY, threadList.view.width, threadList.view.height)
    readonly property bool arrivalsShown: threadList.landed && threadList.stuck && attended
    readonly property alias messageMenu: messageMenu
    readonly property alias mailFolds: folds
    readonly property alias playingId: voice.messageId
    readonly property alias playerPlaying: voice.playing
    readonly property alias playedShare: voice.share

    function focusField(): void { composer.focusField() }
    function followEnd(): void { threadList.follow() }
    function openFind(): void { if (key !== "") find.open() }
    function stepBack(): bool {
        if (details.shown)
            return details.close()
        if (find.visible)
            return find.close()
        return forward.close() || composer.stepBack()
    }
    function seek(messageId: string, ts: real): void { seeker.start(messageId, ts) }
    function toggleDetails(): void { details.shown ? details.close() : details.open() }
    function view(messageId: string): void {
        if (narrow)
            photoPicked(messageId)
        else
            viewer.openAt(messageId)
    }

    function args(extra: var): var { return Object.assign({ service: service, chat: chatId }, extra) }
    function act(verb: string, extra: var, then: var, settled: var): void {
        Core.call(`inbox.${verb}`, args(extra), (ok, answer) => {
            if (settled)
                settled()
            if (!ok) {
                Core.logged(`inbox: ${verb}`)(ok, answer)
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
    function react(messageId: string, emoji: string): void { act("react", { message: messageId, emoji: emoji }) }
    function vote(message: var, options: var): void { act("vote", { message: message.id, options: options }) }
    function press(message: var, row: int, column: int): void {
        act("press", { message: message.id, row: row, column: column }, answer => {
            if (answer.answer)
                complain(answer.answer)
        })
    }
    function reply(message: var): void { composer.replyTo(message, false) }
    function replyAll(message: var): void { composer.replyTo(message, true) }
    function openOriginal(message: var): void { act("original", { message: message.id }) }
    function openAttachment(message: var, index: int, settled: var): void {
        act("attachment", { message: message.id, index: index }, null, settled)
    }
    function edit(message: var): void { composer.edit(message) }
    function sendAgain(message: var): void { act("send_again", { message: message.id }) }
    function dropUnsent(message: var): void { act("drop_unsent", { message: message.id }) }
    function forwardMessage(message: var): void {
        forward.ask("Forward to", false, to => act("forward", { message: message.id, to: to.chat },
                                                    () => complain(`Forwarded to ${to.name}`)))
    }
    function shareContact(): void {
        forward.ask("Share a contact", true, person => act("send_contact", { person: person.chat }))
    }
    function fetch(message: var): void { act("fetch", { message: message.id, open: true }) }
    function openLink(message: var, link: string): void {
        if (link.startsWith("mention:"))
            openMention(message, Number(link.slice("mention:".length)))
        else
            Core.call("spawn.open", { uri: link }, Core.logged("inbox: open a link"))
    }
    function openMention(message: var, index: int): void {
        const ids = message.mention_ids ?? []
        if (index < ids.length && ids[index])
            chatPicked(service, ids[index])
    }
    function openChat(id: string): void { chatPicked(service, id) }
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
        return voice.messageId === message.id && voice.duration > 0 ? voice.remaining : message.length ?? ""
    }

    onKeyChanged: {
        attendTold = false
        composer.switchTo(key)
        threadList.reset()
        folds.forget()
        find.close()
        details.close()
        forward.close()
        voice.stop()
    }
    onAttendedChanged: tellAttended()
    Connections {
        target: threadList
        function onStuckChanged() { conversation.tellAttended() }
        function onOlderWanted() { conversation.loadOlder() }
    }
    property bool attendTold: false
    function tellAttended(): void {
        if (!stateTopic.ready || chatState.loading !== false || chat.id !== chatId)
            return
        attendTold = true
        Core.call("inbox.attend", args({ attended: attended, bottom: threadList.stuck }), Core.logged("inbox: attend"))
    }
    function loadOlder(): void {
        if (chatState.more && !chatState.loading)
            Core.call("inbox.more", args({}), Core.logged("inbox: more"))
    }

    Keys.onPressed: event => {
        if (event.key === Qt.Key_F && (event.modifiers & Qt.ControlModifier)) {
            openFind()
            event.accepted = true
        } else if (event.key === Qt.Key_Escape) {
            if (!stepBack())
                closed()
            event.accepted = true
        }
    }

    Topic {
        id: stateTopic
        name: conversation.key !== "" ? `inbox.chat/${conversation.key}` : ""
        onChanged: if (conversation.chatState.loading === false && !conversation.attendTold) conversation.tellAttended()
    }
    Topic { id: rowsSource; name: conversation.key !== "" ? `inbox.thread/${conversation.key}` : "" }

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
                mentioned: !!conversation.chat.mentioned
                loading: !!conversation.chatState.loading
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
                visible: conversation.appFooter === null
                width: below.width
                chatView: conversation
                attachable: !conversation.narrow
                focus: true
            }
            Loader {
                width: below.width
                active: conversation.appFooter !== null
                sourceComponent: conversation.appFooter
            }
        }
    }

    ThreadDetails {
        id: details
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
}
