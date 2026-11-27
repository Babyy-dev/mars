pragma ComponentBehavior: Bound
import QtQuick

QtObject {
    id: ends

    property var waiting: ({})
    property list<string> jobs: []

    readonly property Topic topic: Topic {
        id: jobTopic
        name: ends.jobs.length > 0 ? "fileops.jobs" : ""
        onListChanged: ends.settle(jobTopic.list)
    }

    function follow(job: string, then: var): void {
        waiting[job] = then
        jobs = jobs.concat([job])
        if (jobTopic.ready)
            settle(jobTopic.list)
    }
    function trouble(row: var, unless: string): string {
        const problem = row.problems.find(problem => problem.code !== unless)
        if (problem)
            return problem.msg
        return row.phase === "failed" ? row.outcome[0] ?? "" : ""
    }
    function forget(): void {
        jobs = []
        waiting = {}
    }
    function settle(rows: list<var>): void {
        const ended = rows.filter(row => row.ended && jobs.includes(row.id))
        if (ended.length === 0)
            return
        jobs = jobs.filter(job => !ended.some(row => row.id === job))
        ended.forEach(row => {
            const then = waiting[row.id]
            delete waiting[row.id]
            then(row)
        })
    }
}
