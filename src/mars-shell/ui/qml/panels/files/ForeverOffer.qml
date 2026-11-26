pragma ComponentBehavior: Bound
import QtQuick

QtObject {
    id: offer

    required property FileBrowser browser
    required property string window
    required property DeleteForever asking
    property list<string> waitingFor: []

    readonly property Topic jobs: Topic {
        id: jobTopic
        name: offer.waitingFor.length > 0 ? "fileops.jobs" : ""
        onListChanged: offer.settle(jobTopic.list)
    }

    function trash(paths: list<string>): void {
        browser.run("fileops.trash", { paths: paths, window: window }, started => offer.follow(started.job))
    }
    function follow(job: string): void {
        waitingFor = waitingFor.concat([job])
    }
    function settle(rows: list<var>): void {
        const ended = rows.filter(row => row.ended && waitingFor.includes(row.id))
        if (ended.length === 0)
            return
        waitingFor = waitingFor.filter(job => !ended.some(row => row.id === job))
        ended.filter(row => row.forever).forEach(row => offer.ask(row))
    }
    function ask(row: var): void {
        const shown = row.problems.filter(problem => problem.code === "no_trash_here")
        const name = row.trashless === 1 && shown.length === 1 ? Format.baseName(shown[0].path) : ""
        asking.askWhereNoTrash(row.trashless, name, () => offer.deleteForever(row.forever))
    }
    function deleteForever(token: string): void {
        browser.run("fileops.undo", { undo: token, window: window }, null)
    }
}
