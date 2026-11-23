pragma ComponentBehavior: Bound
import QtQuick

QtObject {
    id: undoing

    required property FileBrowser browser
    required property ConfirmDialog confirm
    required property string window
    property string waitingFor: ""

    readonly property Topic jobs: Topic {
        id: jobTopic
        name: undoing.waitingFor !== "" ? "fileops.jobs" : ""
        onListChanged: undoing.settle(jobTopic.list)
    }

    function undo(): void {
        if (browser.elsewhere)
            return
        browser.run("fileops.undo", { window: window }, started => undoing.waitingFor = started.job)
    }
    function settle(rows: list<var>): void {
        const row = rows.find(entry => entry.id === waitingFor)
        if (!row || !row.ended)
            return
        waitingFor = ""
        const left = row.problems.filter(problem => problem.code === "no_trash")
        if (row.undo && left.length > 0)
            askToDelete(row.undo, left.length + row.problems_more)
    }
    function askToDelete(token: string, count: int): void {
        const named = count === 1 ? "1 item" : `${count} items`
        confirm.ask(`Delete ${named} forever?`, "This drive has no Trash, so they can't be put there. This can't be undone.", "Delete Forever",
                    () => undoing.browser.run("fileops.undo", { undo: token, window: undoing.window }, null))
    }
}
