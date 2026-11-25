pragma ComponentBehavior: Bound
import QtQuick

QtObject {
    id: keys

    required property Emoji panel

    function pressInStrip(event: var, ctrl: bool, shift: bool, enter: bool): bool {
        if (event.key === Qt.Key_Left || event.key === Qt.Key_Right) {
            keys.panel.stripPos = Math.max(0, Math.min(keys.panel.lastTone, keys.panel.stripPos + (event.key === Qt.Key_Right ? 1 : -1)))
            return true
        }
        if (enter) {
            keys.panel.pickTone(ctrl, shift)
            return true
        }
        keys.panel.stripFor = -1
        return event.key === Qt.Key_Escape || (ctrl && event.key === Qt.Key_T)
    }

    function handle(event: var): void {
        const ctrl = (event.modifiers & Qt.ControlModifier) !== 0
        const shift = (event.modifiers & Qt.ShiftModifier) !== 0
        const enter = event.key === Qt.Key_Return || event.key === Qt.Key_Enter
        if (keys.panel.stripFor >= 0 && pressInStrip(event, ctrl, shift, enter)) {
            event.accepted = true
            return
        }
        if (event.key === Qt.Key_Escape)
            return
        if (!navigate(event, ctrl, shift, enter))
            return
        event.accepted = true
    }

    function navigate(event: var, ctrl: bool, shift: bool, enter: bool): bool {
        const panel = keys.panel
        const empty = panel.searchEmpty
        if (event.key === Qt.Key_Left || event.key === Qt.Key_Right)
            panel.select(panel.sel + (event.key === Qt.Key_Right ? 1 : -1), true)
        else if (event.key === Qt.Key_Up || event.key === Qt.Key_Down)
            panel.moveVertical(event.key === Qt.Key_Down ? 1 : -1)
        else if (event.key === Qt.Key_PageUp || event.key === Qt.Key_PageDown)
            panel.moveVertical(event.key === Qt.Key_PageDown ? panel.pageLines : -panel.pageLines)
        else if (event.key === Qt.Key_Tab || event.key === Qt.Key_Backtab)
            panel.cycleTab(event.key === Qt.Key_Backtab || shift ? -1 : 1)
        else if (ctrl && event.key === Qt.Key_T)
            panel.openStrip()
        else if (ctrl && event.key === Qt.Key_K && panel.current && panel.current.kind === "emoji")
            panel.openKitchen(panel.current.key)
        else if (event.key === Qt.Key_Backspace && panel.base !== "" && empty && !panel.tray.length)
            panel.openKitchen("")
        else if (enter)
            panel.choose(ctrl, shift)
        else if (event.key === Qt.Key_Backspace && panel.tray.length && empty)
            panel.tray = panel.tray.slice(0, -1)
        else
            return false
        return true
    }
}
