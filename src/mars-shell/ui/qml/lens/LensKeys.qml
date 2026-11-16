pragma ComponentBehavior: Bound
import QtQuick

QtObject {
    id: keys

    required property Lens lens
    required property Choice choice
    readonly property var letters: ({ [Qt.Key_T]: "translate", [Qt.Key_S]: "search", [Qt.Key_L]: "lens", [Qt.Key_I]: "image" })
    readonly property var moves: ({ [Qt.Key_Left]: "left", [Qt.Key_Right]: "right", [Qt.Key_Up]: "up", [Qt.Key_Down]: "down", [Qt.Key_Home]: "home", [Qt.Key_End]: "end" })

    function stepTo(way: string, from: int): int {
        const words = lens.words
        const word = words[from]
        if (way === "left")
            return Math.max(from - 1, 0)
        if (way === "right")
            return Math.min(from + 1, words.length - 1)
        return word[way]
    }

    function moveFocus(way: string, extend: bool): bool {
        if (!lens.words.length)
            return false
        if (!choice.picked) {
            choice.pick(0, 0)
            return true
        }
        const to = stepTo(way, choice.focusWord)
        choice.pick(extend ? choice.anchorWord : to, to)
        return true
    }

    function stepBack(editing: bool): void {
        if (editing)
            lens.focusCanvas()
        else if (lens.sheetUp)
            choice.clear()
        else if (lens.overlayOn)
            lens.translateScreen(false)
        else if (lens.mode === "text")
            lens.setMode("circle")
        else
            lens.close()
    }

    function chord(k: int, ctrl: bool, shift: bool, editing: bool): bool {
        if ((k === Qt.Key_Return || k === Qt.Key_Enter) && lens.sheetUp && (ctrl || !editing)) {
            lens.act(shift && lens.translationText !== "" ? "copy-translation" : "copy")
            return true
        }
        if (ctrl && k === Qt.Key_S && lens.sheetUp) {
            lens.act("save")
            return true
        }
        if (ctrl && k === Qt.Key_A && !editing) {
            lens.setMode("text")
            choice.selectAll()
            return true
        }
        return false
    }

    function plain(event: var, ctrl: bool, shift: bool): bool {
        const k = event.key
        if (k === Qt.Key_Tab || k === Qt.Key_Backtab) {
            lens.setMode(lens.mode === "text" ? "circle" : "text")
            return true
        }
        if (moves[k] && (choice.picked || lens.mode === "text") && moveFocus(moves[k], shift))
            return true
        if (ctrl && k === Qt.Key_C && lens.sheetUp) {
            lens.act("copy")
            return true
        }
        if (!ctrl && shift && k === Qt.Key_T) {
            lens.cycleLanguage(1)
            return true
        }
        if (lens.sheetUp && !ctrl && !shift && letters[k]) {
            lens.act(letters[k])
            return true
        }
        return typed(event.text, ctrl)
    }

    function typed(text: string, ctrl: bool): bool {
        if (ctrl || lens.sheetUp || text.length === 0 || text.charCodeAt(0) <= 31)
            return false
        lens.typeIntoSearch(text)
        return true
    }

    function pressed(event: var, editing: bool): void {
        const ctrl = (event.modifiers & Qt.ControlModifier) !== 0
        const shift = (event.modifiers & Qt.ShiftModifier) !== 0
        if (event.key === Qt.Key_Escape) {
            stepBack(editing)
            event.accepted = true
            return
        }
        if (chord(event.key, ctrl, shift, editing) || (!editing && plain(event, ctrl, shift)))
            event.accepted = true
    }
}
