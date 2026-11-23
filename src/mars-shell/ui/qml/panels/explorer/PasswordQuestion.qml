pragma ComponentBehavior: Bound
import QtQuick

WindowDialog {
    id: question

    required property string window
    required property FileBrowser browser
    property string notice: ""
    property string shookFor: ""
    property int shookAt: 0

    readonly property Topic jobs: Topic { name: "fileops.jobs" }
    readonly property bool extracting: jobs.list.some(row => row.window === question.window && row.kind === "extract"
                                                      && row.phase !== "done" && row.phase !== "canceled")
    readonly property Topic prompts: Topic { name: question.browser.inArchive || question.extracting ? "prompts" : "" }
    readonly property var asked: prompts.list.find(row => row.kind === "files.archive_password" && question.mine(row)) ?? null
    readonly property string prompt: asked ? asked.id : ""
    readonly property bool asking: !!asked && asked.phase === "asking"

    function mine(row: var): bool {
        if (row.window)
            return row.window === question.window
        const folder = browser.folder
        return folder === row.archive || folder.startsWith(row.archive + "/")
    }
    function status(): string {
        if (notice !== "")
            return notice
        if (!asked)
            return ""
        if (asked.phase === "checking")
            return "Checking…"
        return asked.error ?? ""
    }
    function submit(): void {
        if (!asking || field.text === "")
            return
        notice = ""
        Core.call("prompt.answer", { id: prompt, text: field.text }, (ok, reply) => {
            if (!ok)
                question.notice = reply.msg ?? reply.code ?? ""
        })
        field.clear()
    }
    function shakeOnFailure(): void {
        if (!asked)
            return
        if (asked.id !== shookFor) {
            shookFor = asked.id
            shookAt = asked.failed
            return
        }
        if (asked.failed > shookAt) {
            shookAt = asked.failed
            shake()
        }
    }

    title: asked ? `“${asked.name ?? Format.baseName(asked.archive)}” is locked` : ""
    firstFocus: field
    onPromptChanged: {
        notice = ""
        field.clear()
        if (prompt !== "")
            open()
        else
            close()
    }
    onAskedChanged: shakeOnFailure()
    onAskingChanged: {
        if (asking && isOpen)
            field.focusField()
    }
    onDismissed: {
        field.clear()
        if (prompt !== "")
            Core.send("prompt.cancel", { id: prompt })
    }

    Txt {
        width: parent.width
        role: "sub"
        wrapMode: Text.Wrap
        text: "Enter the archive’s password to open it."
    }
    Field {
        id: field
        objectName: "archivePassword.field"
        width: parent.width
        password: true
        placeholder: "Password"
        enabled: question.asking
        onAccepted: question.submit()
        onKeyPressed: event => {
            if (event.key !== Qt.Key_Escape)
                return
            question.dismiss()
            event.accepted = true
        }
    }
    Txt {
        width: parent.width
        height: Math.max(Tokens.authStatusHeight, implicitHeight)
        role: question.notice !== "" || (question.asking && question.asked.error) ? "danger" : "caption"
        wrapMode: Text.Wrap
        text: question.status()
    }

    buttons: [
        Button {
            filled: true
            text: "Cancel"
            onClicked: question.dismiss()
        },
        Button {
            kind: "primary"
            text: "Unlock"
            enabled: question.asking && field.text !== ""
            onClicked: question.submit()
        }
    ]
}
