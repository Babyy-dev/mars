pragma ComponentBehavior: Bound
import QtQuick

QtObject {
    id: offer

    required property FileBrowser browser
    required property string window
    required property DeleteForever asking

    readonly property JobEnds ends: JobEnds {}

    signal deleted(var row)

    function follow(job: string): void {
        ends.follow(job, row => {
            if (row.forever)
                offer.ask(row)
        })
    }
    function forget(): void {
        ends.forget()
    }
    function ask(row: var): void {
        const shown = row.problems.filter(problem => problem.code === "no_trash_here")
        const name = row.trashless === 1 && shown.length === 1 ? Format.baseName(shown[0].path) : ""
        asking.askWhereNoTrash(row.trashless, name, () => offer.deleteForever(row.forever))
    }
    function followDeleting(job: string): void {
        ends.follow(job, row => offer.deleted(row))
    }
    function deleteForever(token: string): void {
        browser.run("fileops.undo", { undo: token, window: window }, started => offer.followDeleting(started.job))
    }
}
