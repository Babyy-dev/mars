pragma ComponentBehavior: Bound
import QtQuick

QtObject {
    id: cuts

    property var waiting: ({})

    readonly property Topic jobs: Topic {
        id: jobTopic
        name: Object.keys(cuts.waiting).length > 0 ? "fileops.jobs" : ""
        onListChanged: cuts.settle(jobTopic.list)
    }

    function clearAfter(job: string, offered: var): void {
        waiting = Object.assign({ [job]: offered }, waiting)
        Core.send("explorer.pasting", { job: job, types: offered })
    }
    function moving(offered: var): bool {
        const wanted = JSON.stringify(offered)
        return Object.values(waiting).some(waited => JSON.stringify(waited) === wanted)
    }
    function settle(rows: list<var>): void {
        const left = Object.assign({}, waiting)
        for (const row of rows) {
            if (!(row.id in left) || !row.ended)
                continue
            if (row.phase === "done" && row.problems.length === 0)
                Shell.clearClipboardHolding(left[row.id])
            delete left[row.id]
        }
        if (Object.keys(left).length !== Object.keys(waiting).length)
            waiting = left
    }
}
