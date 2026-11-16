pragma ComponentBehavior: Bound
import QtQuick

FocusScope {
    id: composing

    required property ChatView chatView
    property bool attachable: true
    property var drafts: ({})
    property string key
    property var replying: null
    property var editing: null
    property string attachment
    property bool recording: false
    property int recordedSeconds: 0
    property string said
    property var picked: []

    readonly property MultilineField field: row.field
    readonly property string typed: field.text
    readonly property bool forming: poll.visible || place.visible
    readonly property bool ready: typed.trim() !== "" || attachment !== "" || recording
    readonly property bool micShown: !ready && editing === null

    implicitHeight: column.implicitHeight

    function focusField(): void { field.focusField() }
    function say(text: string): void { said = text }

    function switchTo(newKey: string): void {
        const kept = Object.assign({}, drafts)
        if (key !== "" && typed.trim() !== "")
            kept[key] = typed
        else
            delete kept[key]
        clear()
        key = newKey
        field.text = kept[newKey] ?? ""
        delete kept[newKey]
        drafts = kept
        mentionList.forget()
        history.reset()
    }
    function recall(older: bool): bool {
        if (editing !== null)
            return false
        return older ? history.older() : history.newer()
    }
    function clear(): void {
        if (recording)
            endRecording(false)
        field.clear()
        attachment = ""
        replying = null
        editing = null
        said = ""
        picked = []
        poll.close()
        place.close()
        linkPreview.drop()
    }
    function stepBack(): bool {
        if (poll.close() || place.close() || mentionList.shut())
            return true
        if (replying === null && editing === null && attachment === "" && !recording)
            return false
        replying = null
        if (editing !== null) {
            editing = null
            field.clear()
        }
        if (recording)
            endRecording(false)
        attachment = ""
        return true
    }
    function replyTo(message: var): void {
        editing = null
        replying = message
        focusField()
    }
    function edit(message: var): void {
        replying = null
        attachment = ""
        editing = message
        picked = (message.mentions ?? []).map((name, i) => ({ name: name, id: (message.mention_ids ?? [])[i] ?? "" }))
        field.text = message.text ?? ""
        field.input.cursorPosition = field.text.length
        focusField()
    }
    function attach(path: string): void {
        attachment = path
        editing = null
        focusField()
    }
    function send(): void {
        if (recording)
            return endRecording(true)
        const text = typed.trim()
        if (editing !== null)
            return sendEdit(text)
        if (text === "" && attachment === "")
            return
        const sent = { text: text, mentions: picked, reply_to: replying ? replying.id : "", preview: linkPreview.wantedWithSend(),
                       path: attachment }
        const verb = attachment !== "" ? "send_file" : "send"
        history.remember(text)
        clear()
        chatView.followEnd()
        typing.sent()
        Core.call(`inbox.${verb}`, chatView.args(sent), (ok, answer) => {
            if (ok)
                return
            Core.logged(`inbox: ${verb}`)(ok, answer)
            if (composing.typed === "" && composing.attachment === "") {
                composing.field.text = sent.text
                composing.attachment = sent.path
                if (answer.detail?.message)
                    composing.chatView.dropUnsent({ id: answer.detail.message })
            }
            composing.say(`Not sent: ${answer.msg ?? ""}`)
        })
    }
    function sendEdit(text: string): void {
        const message = editing
        const mentioned = picked
        clear()
        if (text !== "" && text !== (message.text ?? "").trim())
            chatView.act("edit", { message: message.id, text: text, mentions: mentioned })
    }
    function startRecording(): void {
        recording = true
        recordedSeconds = 0
        chatView.act("record", {})
    }
    function endRecording(send: bool): void {
        recording = false
        if (send)
            chatView.followEnd()
        chatView.act("stop_recording", { send: send })
    }

    onTypedChanged: if (typed !== "") said = ""

    Timer {
        interval: Tokens.clockTickMs
        repeat: true
        running: composing.recording
        onTriggered: composing.recordedSeconds += 1
    }
    ComposeHistory {
        id: history
        rows: composing.chatView.threadRows.rows
        field: composing.field
    }
    ComposeTyping {
        id: typing
        chatView: composing.chatView
        typed: composing.typed
        quiet: composing.editing !== null
    }
    LinkPreview {
        id: linkPreview
        chatView: composing.chatView
        typed: composing.typed
        wanted: composing.editing === null && composing.attachment === ""
    }

    DropArea {
        anchors.fill: parent
        onDropped: drop => {
            if (drop.hasUrls)
                composing.attach(decodeURIComponent(drop.urls[0].toString().replace(/^file:\/{2}/, "")))
        }
    }

    Column {
        id: column
        width: composing.width
        MentionList {
            id: mentionList
            width: column.width
            chatView: composing.chatView
            field: composing.field
            onChosen: (name, id) => composing.picked = composing.picked.concat([{ name: name, id: id }])
        }
        ComposeStrips {
            width: column.width
            composer: composing
            preview: linkPreview
        }
        PollForm {
            id: poll
            width: column.width
            onSent: (question, options, selectable) => {
                composing.focusField()
                composing.chatView.act("send_poll", { question: question, options: options, selectable: selectable })
            }
            onClosed: composing.focusField()
        }
        PlaceForm {
            id: place
            width: column.width
            chatView: composing.chatView
            onClosed: composing.focusField()
        }
        ComposeRow {
            id: row
            visible: !composing.forming
            width: column.width
            composer: composing
            mentions: mentionList
            onPollAsked: {
                composing.replying = null
                composing.editing = null
                poll.open()
            }
            onPlaceAsked: {
                composing.replying = null
                composing.editing = null
                poll.close()
                place.open()
            }
        }
    }
}
