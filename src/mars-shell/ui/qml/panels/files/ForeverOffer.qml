pragma ComponentBehavior: Bound
import QtQuick

QtObject {
    id: offer

    required property FileBrowser browser
    required property string window
    property list<string> waitingFor: []
    signal offered(string token, string question)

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
        ended.filter(row => row.forever).forEach(row => offer.offered(row.forever, question(row)))
    }
    function question(row: var): string {
        const shown = row.problems.filter(problem => problem.code === "no_trash_here")
        if (row.trashless === 1 && shown.length === 1)
            return `“${Format.baseName(shown[0].path)}” can't go to the Trash here. Delete it forever?`
        return row.trashless === 1 ? "This item can't go to the Trash here. Delete it forever?"
                                   : `These ${Format.number(row.trashless)} items can't go to the Trash here. Delete them forever?`
    }
    function deleteForever(token: string): void {
        browser.run("fileops.undo", { undo: token, window: window }, null)
    }
}
