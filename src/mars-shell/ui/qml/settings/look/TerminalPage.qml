pragma ComponentBehavior: Bound
import QtQuick

SettingsPage {
    id: page

    readonly property var offered: promptsTopic.data
    readonly property var prompts: offered.prompts ?? []
    readonly property string inEffect: terminalTopic.data.prompt ?? ""
    readonly property var shownPrompt: prompts.find(prompt => prompt.id === promptPick.shown) ?? null

    function choose(id: string): void {
        promptPick.choose(id, (prompt, done) => page.run("terminal.prompt", { id: prompt, try: true }, done))
    }

    HeldPick { id: promptPick; inEffect: page.inEffect; oneAtATime: true }

    Topic { id: promptsTopic; name: "terminal.prompts" }
    Topic { id: terminalTopic; name: "terminal" }

    head: Column {
        width: parent.width
        Header { width: parent.width; text: "Prompt"; first: true }
        PageNote {
            text: "Powered by Oh My Zsh. New terminals start with the one you save."
        }
        Gap {}
        CardFace {
            width: parent.width
            implicitHeight: preview.implicitHeight
            visible: page.shownPrompt !== null
            radius: Tokens.card
            color: Theme.role("terminal_bg")
            TerminalPicture {
                id: preview
                width: parent.width
                lines: page.shownPrompt ? page.shownPrompt.lines.slice(-Tokens.promptPreviewRows) : []
                rows: Tokens.promptPreviewRows
                columns: page.offered.columns ?? 0
                codeFont: Tokens.fontMono
                emojiFont: Tokens.fontEmoji
                inset: Tokens.cardPad
                pixelSize: Tokens.promptPreviewPixels
            }
        }
    }

    Gap { height: Tokens.groupGap }
    SettingsGroup {
        visible: page.prompts.length > 0
        Repeater {
            model: page.prompts
            PromptRow {
                required property var modelData
                title: modelData.id
                titleStrong: true
                value: modelData.id === page.offered.default ? "Default" : ""
                lines: modelData.lines.slice(modelData.last ?? 0)
                columns: page.offered.columns ?? 0
                chosen: modelData.id === promptPick.shown
                applying: promptPick.holds(modelData.id)
                onClicked: page.choose(modelData.id)
            }
        }
    }
    PageNote {
        visible: promptsTopic.ready && page.prompts.length === 0
        role: "empty"
        text: "None yet"
    }
}
