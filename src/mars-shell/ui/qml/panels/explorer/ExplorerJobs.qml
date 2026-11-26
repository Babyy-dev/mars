pragma ComponentBehavior: Bound
import QtQuick

QtObject {
    id: jobs

    required property ExplorerApp app

    readonly property Topic summary: Topic { name: "fileops.summary" }
    readonly property list<var> destinations: summary.data.destinations ?? []
    readonly property bool anyRow: (summary.data.active ?? 0) > 0 || (summary.data.troubled ?? 0) > 0
    readonly property Topic followed: Topic { name: jobs.anyRow ? "fileops.jobs" : "" }
    readonly property list<var> rows: followed.list

    function forWindow(row: var, window: string): bool {
        return jobs.app.asksIn(window, row.window ?? "")
    }
    function askingIn(window: string): list<var> {
        return rows.filter(row => row.phase === "asking" && row.ask?.kind === "clashes" && forWindow(row, window))
    }
    function extractingIn(window: string): bool {
        return rows.some(row => row.kind === "extract" && !row.ended && forWindow(row, window))
    }
    function shown(job: string): bool {
        return rows.some(row => row.id === job && (!row.ended || (row.outcome ?? []).length > 0))
    }
}
