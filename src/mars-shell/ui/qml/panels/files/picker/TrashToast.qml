pragma ComponentBehavior: Bound
import QtQuick

UndoToast {
    id: toast

    required property FileBrowser browser
    property string undo: ""

    function show(undoToken: string, moved: int): void {
        undo = undoToken
        offer(moved === 1 ? "Moved to the Trash" : `Moved ${moved} items to the Trash`)
    }

    onUndone: browser.run("files.untrash", { undo: undo }, reply => toast.browser.chosen = reply.paths)
}
