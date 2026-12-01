pragma ComponentBehavior: Bound
import QtQuick

Item {
    id: jump

    required property FileBrowser browser
    property bool shown: false
    property var answer: ({ folder: null, rest: "", target: null, folders: [] })
    property int current: -1
    property var picked: null

    function show(startText: string): void {
        shown = true
        picked = null
        field.setText(startText)
        field.focusField()
        resolve(startText)
    }
    function hide(): void {
        shown = false
        browser.forceActiveFocus()
    }
    function resolve(text: string): void {
        current = -1
        if (picked && !text.startsWith(picked.shown))
            picked = null
        const ask = picked ? { under: picked.path, text: text.slice(picked.shown.length) } : { text: text }
        Core.call("files.resolve", ask, (ok, reply) => { if (ok && field.text === text) jump.answer = reply })
    }
    function complete(): void {
        const folders = answer.folders ?? []
        const pick = folders[Math.max(0, current)]
        if (!pick)
            return
        picked = { path: pick.path, shown: Shell.shownPath(pick.path) + "/" }
        field.setText(picked.shown)
        resolve(field.text)
    }
    function go(): void {
        const folders = answer.folders ?? []
        const file = current < 0 && answer.target && answer.target_is_folder === false ? answer.target : null
        const where = current >= 0 ? folders[current]?.path : answer.target ?? answer.folder
        hide()
        if (file)
            browser.goToFile(answer.folder, file)
        else if (where)
            browser.goTo(where)
    }

    visible: shown

    MouseArea {
        anchors.fill: parent
        acceptedButtons: Qt.AllButtons
        onPressed: Qt.callLater(jump.hide)
    }
    Glass {
        id: card
        anchors.horizontalCenter: parent.horizontalCenter
        y: Tokens.pad
        width: Math.min(Tokens.pickerJumpWidth, jump.width - 2 * Tokens.pad)
        packed: true
        padded: true

        Column {
            width: card.width - 2 * (Tokens.pad + card.hairline)
            Field {
                id: field
                width: parent.width
                onEdited: text => jump.resolve(text)
                onAccepted: jump.go()
                onKeyPressed: event => {
                    const step = ListKeys.step(event)
                    if (event.key === Qt.Key_Escape)
                        jump.hide()
                    else if (event.key === Qt.Key_Tab)
                        jump.complete()
                    else if (step !== 0)
                        jump.current = Math.max(-1, Math.min((jump.answer.folders ?? []).length - 1, jump.current + step))
                    else
                        return
                    event.accepted = true
                }
            }
            Repeater {
                model: (jump.answer.folders ?? []).slice(0, Tokens.pickerJumpSuggestions)
                ListRow {
                    id: suggestion
                    required property var modelData
                    required property int index
                    padX: Tokens.relatedGap
                    held: jump.current === index
                    onClicked: {
                        jump.current = index
                        jump.go()
                    }
                    Row {
                        spacing: Tokens.iconGap
                        Glyph { text: Tokens.glyphFolder; font.pixelSize: Tokens.iconSize; tone: "accent" }
                        Txt { text: suggestion.modelData.name }
                    }
                }
            }
        }
    }
}
