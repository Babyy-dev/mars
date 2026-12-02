pragma ComponentBehavior: Bound
import QtQuick

SettingsPage {
    id: page

    readonly property var offered: promptsTopic.data
    readonly property var prompts: offered.prompts ?? []
    readonly property string inEffect: terminalTopic.data.prompt ?? ""
    readonly property string shown: pending !== "" ? pending : inEffect
    readonly property var shownPrompt: prompts.find(prompt => prompt.id === shown) ?? null
    property string pending

    function choose(id: string): void {
        if (id === shown || pending !== "")
            return
        pending = id
        run("terminal.prompt", { id: id, try: true }, () => page.pending = "")
    }

    Topic { id: promptsTopic; name: "terminal.prompts" }
    Topic { id: terminalTopic; name: "terminal" }

    head: Column {
        x: page.inset
        width: page.contentWidth
        Header { width: parent.width; text: "Prompt"; first: true }
        Txt {
            x: Tokens.pad
            width: parent.width - 2 * Tokens.pad
            role: "sub"
            wrapMode: Text.Wrap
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
        x: page.inset
        width: page.contentWidth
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
                chosen: modelData.id === page.shown
                applying: modelData.id === page.pending
                onClicked: page.choose(modelData.id)
            }
        }
    }
    Txt {
        x: page.inset + Tokens.pad
        visible: promptsTopic.ready && page.prompts.length === 0
        role: "empty"
        text: "None yet"
    }
    Gap { height: Tokens.settingsPaneBottom + Tokens.saveBarRoom }
}
