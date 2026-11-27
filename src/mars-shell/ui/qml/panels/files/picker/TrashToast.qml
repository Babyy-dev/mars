pragma ComponentBehavior: Bound
import QtQuick

UndoToast {
    id: toast

    required property FileBrowser browser
    property string undo: ""
    property list<string> moved: []

    readonly property JobEnds ends: JobEnds {}

    function follow(job: string, paths: list<string>): void {
        ends.follow(job, row => toast.trashEnded(row, paths))
    }
    function forget(): void {
        ends.forget()
        dismiss()
    }
    function stayed(row: var): list<string> {
        return row.problems.map(problem => problem.path)
    }
    function trashEnded(row: var, paths: list<string>): void {
        const refused = ends.trouble(row, "no_trash_here")
        if (refused)
            browser.notice = refused
        if (!row.undo)
            return
        const kept = stayed(row)
        undo = row.undo
        moved = paths.filter(path => !kept.includes(path))
        offer(moved.length === 1 ? "Moved to the Trash" : `Moved ${moved.length} items to the Trash`)
    }
    function undoEnded(row: var, paths: list<string>): void {
        const kept = stayed(row)
        browser.chosen = paths.filter(path => !kept.includes(path))
        const trouble = ends.trouble(row, "")
        if (trouble)
            browser.notice = trouble
    }

    onUndone: {
        const paths = moved
        browser.run("fileops.undo", { undo: undo, window: browser.windowToken },
                    started => toast.ends.follow(started.job, row => toast.undoEnded(row, paths)))
    }
}
