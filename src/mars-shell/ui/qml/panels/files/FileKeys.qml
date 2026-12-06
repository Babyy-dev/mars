pragma ComponentBehavior: Bound
import QtQuick

QtObject {
    id: keys

    required property FileBrowser browser
    readonly property var views: ({ [Qt.Key_1]: "list", [Qt.Key_2]: "grid", [Qt.Key_3]: "columns" })

    function handle(event: KeyEvent, across: int): bool {
        const control = event.modifiers & Qt.ControlModifier
        const shift = event.modifiers & Qt.ShiftModifier
        if (ListKeys.asksMenu(event)) {
            browser.menuAtCursor()
            return true
        }
        const arrow = event.key === Qt.Key_Up || event.key === Qt.Key_Down
        const tab = event.key === Qt.Key_Tab || event.key === Qt.Key_Backtab
        const line = tab || (control && (arrow || shift)) ? 0 : ListKeys.step(event)
        if (line !== 0) {
            browser.step(line * (arrow ? across : 1), shift)
            return true
        }
        return control ? withControl(event) : withoutControl(event, across)
    }

    function anywhere(event: KeyEvent): bool {
        if (event.key !== Qt.Key_L || event.modifiers !== Qt.ControlModifier)
            return false
        browser.jumpFromHere()
        return true
    }

    function withControl(event: KeyEvent): bool {
        const shift = event.modifiers & Qt.ShiftModifier
        if (views[event.key] !== undefined)
            browser.setView(views[event.key])
        else if (event.key === Qt.Key_Up)
            browser.goUp()
        else if (event.key === Qt.Key_Down)
            browser.open(browser.cursor)
        else if (event.key === Qt.Key_Return || event.key === Qt.Key_Enter)
            browser.acceptAsked()
        else if (event.key === Qt.Key_F)
            browser.jumpToSearch()
        else if (shift && event.key === Qt.Key_N)
            browser.newFolder()
        else if (shift && (event.key === Qt.Key_Period || event.key === Qt.Key_Greater))
            browser.showHidden(!browser.hiddenShown)
        else if (event.key === Qt.Key_A && browser.multiple)
            browser.chooseAll()
        else
            return false
        return true
    }

    function withoutControl(event: KeyEvent, across: int): bool {
        const moves = { [Qt.Key_Left]: across > 1 ? -1 : 0, [Qt.Key_Right]: across > 1 ? 1 : 0 }
        if (moves[event.key])
            browser.step(moves[event.key], event.modifiers)
        else if (event.key === Qt.Key_Return || event.key === Qt.Key_Enter)
            browser.open(browser.cursor)
        else if (event.key === Qt.Key_F2)
            browser.startRename()
        else if (event.key === Qt.Key_Delete)
            event.modifiers & Qt.ShiftModifier ? browser.askedToDelete(browser.chosen) : browser.trashChosen()
        else if (event.key === Qt.Key_Space)
            browser.quickLook()
        else
            return typing(event)
        return true
    }

    function typing(event: KeyEvent): bool {
        if (event.text === "~" || event.text === "/")
            browser.jump(event.text)
        else if (ListKeys.typedLetter(event) !== "")
            browser.typeAhead(event.text)
        else
            return false
        return true
    }
}
