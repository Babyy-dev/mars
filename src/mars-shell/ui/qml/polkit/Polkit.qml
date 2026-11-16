pragma ComponentBehavior: Bound
import QtQuick

Sheet {
    id: polkit
    name: "polkit"
    backdropCloses: false

    readonly property string glyphLock: "\u{F033E}"
    readonly property var preview: ({
        id: "",
        message: "Authentication is needed to run `/usr/bin/true' as the super user",
        program: "/usr/bin/true",
        phase: "asking",
        ask: { text: "Password:", echo: false },
        failed: 0
    })
    property bool previewing: false
    readonly property var asked: prompts.list.find(p => p.kind === "auth") ?? null
    readonly property var request: asked ?? (previewing ? preview : null)
    readonly property bool asking: !!request && request.phase === "asking"
    readonly property var ask: asking ? request.ask : null
    property string shookFor: ""
    property int shookAt: 0

    function placeholder(): string {
        const said = ask ? ask.text.trim().replace(/:+$/, "").trim() : ""
        return said === "" || said.toLowerCase() === "password" ? "Password" : said
    }

    function status(): string {
        if (!request)
            return ""
        if (request.phase === "checking")
            return "Checking…"
        return request.error ?? request.info ?? (request.as_other ? `as ${request.as_other}` : "")
    }

    function submit(): void {
        if (!asking || field.text === "" || request.id === "")
            return
        Core.call("prompt.answer", { id: request.id, text: field.text }, Core.logged("polkit: answer"))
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
            nudge.shove(Tokens.authShakeKick)
        }
    }

    Topic {
        id: prompts
        name: "prompts"
        onListChanged: polkit.shakeOnFailure()
    }

    onAskedChanged: {
        if (asked)
            previewing = false
        else if (prompts.ready && !previewing)
            close()
    }
    onAskChanged: {
        if (!ask)
            return
        field.clear()
        field.focusField()
    }
    onGone: {
        field.clear()
        previewing = false
    }
    function key(event: var): void {
        if (event.key !== Qt.Key_Escape)
            return
        dismiss()
        event.accepted = true
    }

    onKeyPressed: event => key(event)

    Nudge {
        id: nudge
        feel: Feels.wobble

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
                    height: badge.height + Tokens.authBadgeBelow
                    Badge {
                        id: badge
                        large: true
                        glyph: polkit.glyphLock
                        anchors.horizontalCenter: parent.horizontalCenter
                    }
                }
                Txt {
                    width: column.inner
                    role: "headline"
                    horizontalAlignment: Text.AlignHCenter
                    text: "Authentication Required"
                }
                Item { width: 1; height: Tokens.authLineGap }
                Txt {
                    width: column.inner
                    role: "meta"
                    wrapMode: Text.Wrap
                    horizontalAlignment: Text.AlignHCenter
                    text: polkit.request ? polkit.request.message : ""
                }
                Item { width: 1; height: Tokens.authLineGap }
                Txt {
                    id: program
                    width: column.inner
                    role: "caption"
                    mono: true
                    elide: Text.ElideMiddle
                    horizontalAlignment: Text.AlignHCenter
                    text: polkit.request ? polkit.request.program : ""
                    HoverHandler {
                        onHoveredChanged: hovered && program.truncated ? Tip.hover(program, program.text) : Tip.leave(program)
                    }
                }
                Item { width: 1; height: Tokens.authFieldAbove }
                Field {
                    id: field
                    objectName: "polkit.field"
                    width: column.inner
                    password: !polkit.ask || !polkit.ask.echo
                    placeholder: polkit.placeholder()
                    enabled: polkit.asking
                    onAccepted: polkit.submit()
                    onKeyPressed: event => polkit.key(event)
                }
                Item { width: 1; height: Tokens.authStatusAbove }
                Txt {
                    width: column.inner
                    height: Math.max(Tokens.authStatusHeight, implicitHeight)
                    role: polkit.request && polkit.request.phase !== "checking" && polkit.request.error ? "error" : "caption"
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
                        objectName: "polkit.cancel"
                        width: buttons.half
                        height: Tokens.authButtonHeight
                        filled: true
                        text: "Cancel"
                        onClicked: polkit.dismiss()
                    }
                    Button {
                        objectName: "polkit.authenticate"
                        width: buttons.half
                        height: Tokens.authButtonHeight
                        kind: "primary"
                        text: "Authenticate"
                        enabled: polkit.asking && field.text !== ""
                        onClicked: polkit.submit()
                    }
                }
            }
        }
    }
}
