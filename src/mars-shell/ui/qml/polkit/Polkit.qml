pragma ComponentBehavior: Bound
import QtQuick

Sheet {
    id: polkit
    name: "polkit"
    backdropCloses: false
    readonly property var preview: ({
        id: "",
        message: "Authentication is needed to run `/usr/bin/true' as the super user",
        program: "/usr/bin/true",
        action: "org.freedesktop.policykit.exec",
        requester: { app: "Ghostty", icon: "com.mitchellh.ghostty", process: "pkexec", pid: 4242, command: "pkexec /usr/bin/true" },
        phase: "asking",
        ask: { text: "Password:", echo: false },
        failed: 0
    })
    property bool previewing: false
    readonly property var asked: prompts.list.find(p => p.kind === "auth") ?? null
    readonly property var request: asked ?? (previewing ? preview : null)
    readonly property bool keyring: !!request && request.source === "keyring"
    readonly property bool confirming: !!request && request.confirm === true
    readonly property bool asking: !!request && request.phase === "asking"
    readonly property var ask: asking && !confirming ? request.ask : null
    readonly property bool choosingNew: !!ask && ask.new === true
    readonly property var requester: request ? request.requester ?? null : null
    readonly property string who: requester ? requester.app ?? requester.process : ""
    readonly property bool blankNew: choosingNew && field.text === ""
    readonly property bool confirmingBlank: keyring && confirming && request.blank_confirm === true
    readonly property bool mismatched: choosingNew && again.text !== "" && again.text !== field.text
    property string shookFor: ""
    property int shookAt: 0
    property var shownFor: null
    property bool detailsOpen: false
    property bool chosen: false

    function headline(): string {
        if (!request)
            return ""
        if (keyring) {
            const ring = request.keyring ? `the “${request.keyring}” keyring` : "a keyring"
            if (request.purpose === "create")
                return who !== "" ? `${who} wants to create ${ring}` : request.title ?? "New Keyring"
            if (request.purpose === "change")
                return who !== "" ? `${who} wants to change the password of ${ring}` : request.title ?? "Change Keyring Password"
            return who !== "" ? `${who} wants to unlock ${ring}` : request.title ?? "Unlock Keyring"
        }
        return who !== "" ? `${who} wants administrator access` : "Authentication Required"
    }

    function requesterGlyph(): string {
        if (!requester)
            return keyring ? Tokens.glyphKey : Tokens.glyphLocked
        return requester.app ? Tokens.glyphApps : Tokens.glyphTerminal
    }

    function placeholder(): string {
        const asked = request ? request.ask : null
        if (!asked)
            return ""
        if (request.source === "keyring") {
            if (asked.new)
                return "New password"
            return request.keyring === "login" ? "Login password" : "Passphrase"
        }
        const said = asked.text.trim().replace(/:+$/, "").trim()
        if (said !== "" && said.toLowerCase() !== "password")
            return said
        return request.as_other ? `Password for ${request.as_other}` : "Your password"
    }

    function status(): string {
        if (!request)
            return ""
        if (request.phase === "checking")
            return "Checking…"
        if (mismatched)
            return "The passwords don't match"
        return request.error ?? request.info ?? ""
    }

    function ready(): bool {
        if (!asking || request.id === "")
            return false
        if (confirming)
            return true
        if (choosingNew)
            return again.text === field.text
        return field.text !== ""
    }

    function submit(): void {
        if (!ready())
            return
        const answer = { id: request.id }
        if (!confirming)
            answer.text = field.text
        if (request.choice)
            answer.chosen = chosen
        Core.call("prompt.answer", answer, Core.logged("polkit: answer"))
    }

    function dismiss(): void {
        if (asked)
            Core.call("prompt.cancel", { id: asked.id }, Core.logged("polkit: cancel"))
        else
            close()
    }

    function send(args: var): void {
        if (args[0] === "preview" && !asked) {
            previewing = true
            open([])
        }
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
            shake.play()
        }
    }

    function freshRequest(): void {
        const id = request ? request.id : ""
        if (id === shownFor)
            return
        shownFor = id
        detailsOpen = false
        chosen = request && request.choice ? request.choice.chosen : false
    }

    Topic {
        id: prompts
        name: "prompts"
        onListChanged: polkit.shakeOnFailure()
    }

    onRequestChanged: freshRequest()
    onAskedChanged: {
        if (asked)
            previewing = false
        else if (prompts.ready && !previewing)
            close()
    }
    onConfirmingBlankChanged: {
        if (confirmingBlank)
            cancel.forceActiveFocus()
    }
    onAskChanged: {
        if (!ask)
            return
        field.clear()
        again.clear()
        field.focusField()
    }
    onGone: {
        field.clear()
        again.clear()
        previewing = false
    }
    function key(event: var): void {
        if (event.key === Qt.Key_Escape) {
            dismiss()
            event.accepted = true
        } else if (confirming && !confirmingBlank && (event.key === Qt.Key_Return || event.key === Qt.Key_Enter)) {
            submit()
            event.accepted = true
        }
    }

    onKeyPressed: event => key(event)

    Shake { id: shake }

    Item {
        implicitWidth: childrenRect.width
        implicitHeight: childrenRect.height
        transform: Translate { x: shake.offset }

        Glass {
            Column {
                id: column
                width: Tokens.authWidth
                topPadding: Tokens.authPadTop
                leftPadding: Tokens.authPadSide
                rightPadding: Tokens.authPadSide
                bottomPadding: Tokens.authPadBottom

                readonly property real inner: width - leftPadding - rightPadding

                Item {
                    width: column.inner
                    height: Tokens.badgeLarge + Tokens.authBadgeBelow
                    AppBadge {
                        anchors.horizontalCenter: parent.horizontalCenter
                        icon: polkit.requester ? polkit.requester.icon ?? "" : ""
                        glyph: polkit.requesterGlyph()
                        corner: polkit.requester ? (polkit.keyring ? Tokens.glyphKey : Tokens.glyphAdmin) : ""
                    }
                }
                Txt {
                    width: column.inner
                    role: "headline"
                    wrapMode: Text.Wrap
                    horizontalAlignment: Text.AlignHCenter
                    text: polkit.headline()
                }
                Item { width: 1; height: Tokens.authLineGap }
                Txt {
                    width: column.inner
                    role: "meta"
                    wrapMode: Text.Wrap
                    horizontalAlignment: Text.AlignHCenter
                    text: polkit.request ? polkit.request.message ?? "" : ""
                }
                Item {
                    width: column.inner
                    height: details.height + Tokens.authDetailsAbove
                    visible: !!polkit.requester || !!(polkit.request && (polkit.request.action || polkit.request.keyring))
                    DisclosureLine {
                        id: details
                        y: Tokens.authDetailsAbove
                        anchors.horizontalCenter: parent.horizontalCenter
                        text: "Details"
                        open: polkit.detailsOpen
                        onToggled: polkit.detailsOpen = !polkit.detailsOpen
                    }
                }
                Grow {
                    width: column.inner
                    open: polkit.detailsOpen
                    Column {
                        width: parent.width
                        topPadding: Tokens.authLineGap
                        FactRow {
                            visible: !!polkit.requester
                            glyph: Tokens.glyphApps
                            title: "App"
                            value: polkit.requester ? polkit.requester.app ?? "None" : ""
                        }
                        FactRow {
                            visible: !!polkit.requester
                            glyph: Tokens.glyphTerminal
                            title: "Process"
                            value: polkit.requester ? `${polkit.requester.process} · ${polkit.requester.pid}` : ""
                        }
                        FactRow {
                            id: command
                            readonly property string full: polkit.request ? polkit.request.program ?? "" : ""
                            visible: full !== ""
                            glyph: Tokens.glyphTerminal
                            title: "Command"
                            value: full
                            TipHover { text: command.full }
                        }
                        FactRow {
                            readonly property string asked: polkit.keyring ? polkit.request.keyring ?? "" : polkit.request ? polkit.request.action ?? "" : ""
                            visible: asked !== ""
                            glyph: polkit.keyring ? Tokens.glyphKey : Tokens.glyphAdmin
                            title: polkit.keyring ? "Keyring" : "Action"
                            value: asked
                        }
                    }
                }
                Item { width: 1; height: Tokens.authFieldAbove; visible: !polkit.confirming }
                Field {
                    id: field
                    objectName: "polkit.field"
                    visible: !polkit.confirming
                    width: column.inner
                    password: !polkit.ask || !polkit.ask.echo
                    placeholder: polkit.placeholder()
                    enabled: polkit.asking
                    onAccepted: polkit.choosingNew ? again.focusField() : polkit.submit()
                    onKeyPressed: event => polkit.key(event)
                }
                Item { width: 1; height: Tokens.authLineGap; visible: polkit.choosingNew }
                Field {
                    id: again
                    objectName: "polkit.again"
                    visible: polkit.choosingNew
                    width: column.inner
                    password: true
                    placeholder: "Confirm password"
                    enabled: polkit.asking
                    error: polkit.mismatched
                    onAccepted: {
                        if (!polkit.blankNew)
                            polkit.submit()
                    }
                    onKeyPressed: event => polkit.key(event)
                }
                Item { width: 1; height: Tokens.authChoiceAbove; visible: choice.visible }
                CheckLine {
                    id: choice
                    visible: !!polkit.request && !!polkit.request.choice
                    width: column.inner
                    text: polkit.request && polkit.request.choice ? polkit.request.choice.label : ""
                    chosen: polkit.chosen
                    onToggled: polkit.chosen = !polkit.chosen
                }
                Item { width: 1; height: Tokens.authStatusAbove }
                Txt {
                    width: column.inner
                    height: Math.max(Tokens.authStatusHeight, implicitHeight)
                    role: polkit.mismatched || (polkit.request && polkit.request.phase !== "checking" && polkit.request.error) ? "danger" : "caption"
                    wrapMode: Text.Wrap
                    horizontalAlignment: Text.AlignHCenter
                    text: polkit.status()
                }
                Item { width: 1; height: Tokens.authButtonsAbove }
                Row {
                    id: buttons
                    spacing: Tokens.authButtonGap
                    readonly property real half: (column.inner - spacing) / 2
                    Button {
                        id: cancel
                        objectName: "polkit.cancel"
                        width: buttons.half
                        height: Math.max(Tokens.authButtonHeight, implicitHeight)
                        kind: polkit.confirmingBlank ? "primary" : "plain"
                        filled: !polkit.confirmingBlank
                        text: polkit.request ? polkit.request.cancel ?? "Cancel" : "Cancel"
                        onClicked: polkit.dismiss()
                    }
                    Button {
                        objectName: "polkit.authenticate"
                        width: buttons.half
                        height: Math.max(Tokens.authButtonHeight, implicitHeight)
                        kind: polkit.confirmingBlank ? "plain" : "primary"
                        filled: polkit.confirmingBlank
                        tone: polkit.confirmingBlank ? "danger" : ""
                        text: polkit.request ? polkit.request.continue ?? (polkit.keyring ? "Unlock" : "Authenticate") : "Authenticate"
                        enabled: polkit.ready()
                        onClicked: polkit.submit()
                    }
                }
            }
        }
    }
}
