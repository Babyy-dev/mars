pragma ComponentBehavior: Bound
import QtQuick

Item {
    id: reply

    required property Composer composer
    property var heldByChat: ({})
    readonly property ChatView chatView: composer.chatView
    readonly property string mailKey: composer.key !== "" && composer.key === chatView.key && chatView.mail
                                      && chatView.chat.id === chatView.chatId ? composer.key : ""

    onMailKeyChanged: if (mailKey !== "") start()

    function values(): var {
        return { message: composer.replying ? composer.replying.id : "", everyone: composer.everyone, to: [], cc: [], bcc: [],
                 subject: "", text: composer.typed, files: composer.files }
    }
    function edited(): void {
        if (saver.job.service !== "")
            saver.edited(values())
    }
    function start(): void {
        saver.begin(chatView.service, chatView.chatId, false)
        const held = heldByChat[mailKey]
        if (held) {
            composer.files = held.files
            composer.everyone = held.everyone
            composer.replying = held.replying
        }
        saver.loaded(values())
        if (!held && composer.typed === "" && (chatView.chat.draft ?? "") !== "")
            fill()
    }
    function fill(): void {
        const asked = mailKey
        Core.call("inbox.draft", chatView.args({}), (ok, answer) => {
            Core.logged("inbox: draft")(ok, answer)
            if (!ok || asked !== reply.mailKey || reply.composer.typed !== "" || reply.composer.files.length > 0)
                return
            reply.composer.field.text = answer.text ?? ""
            reply.composer.files = answer.files ?? []
            reply.composer.everyone = !!answer.everyone
            reply.composer.replying = reply.chatView.threadRows.list.find(row => row.id === answer.message) ?? null
            saver.loaded(reply.values())
        })
    }
    function leave(): void {
        if (saver.job.service !== "") {
            const next = Object.assign({}, heldByChat)
            if (composer.files.length > 0 || composer.everyone || composer.replying !== null)
                next[composer.key] = { files: composer.files, everyone: composer.everyone, replying: composer.replying }
            else
                delete next[composer.key]
            heldByChat = next
        }
        saver.begin("", "", false)
    }
    function sent(): void {
        saver.loaded(values())
        const next = Object.assign({}, heldByChat)
        delete next[composer.key]
        heldByChat = next
    }
    function afterSaves(then: var): void { saver.afterSaves(then) }

    MailDraft { id: saver }

    Connections {
        target: reply.composer
        function onTypedChanged(): void { reply.edited() }
        function onFilesChanged(): void { reply.edited() }
        function onEveryoneChanged(): void { reply.edited() }
        function onReplyingChanged(): void { reply.edited() }
    }
}
