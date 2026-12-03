pragma ComponentBehavior: Bound
import QtQuick

QtObject {
    id: order

    required property var groups
    required property bool live
    property string sortKey
    property string filter
    property var sorted: ({})
    readonly property string needle: filter.trim().toLowerCase()
    readonly property bool filtering: needle !== ""
    readonly property bool anyShown: groups.some(group => (group.rows ?? []).some(row => matches(row)))

    readonly property int resortEveryMs: 3000
    readonly property real sameBelow: 0.05
    readonly property var fields: ({
        cpu: "cpu_percent",
        memory: "memory_bytes",
        gpu: "gpu_percent",
        energy: "energy_w"
    })

    function rowsOf(groupId: string): var {
        return groups.find(group => group.id === groupId)?.rows ?? []
    }
    function keysOf(groupId: string): list<string> {
        const ids = rowsOf(groupId).map(row => row.id)
        if (sortKey === "")
            return ids
        const kept = (sorted[groupId] ?? []).filter(id => ids.includes(id))
        return kept.concat(ids.filter(id => !kept.includes(id)))
    }
    function named(thing: var): bool {
        return (thing.name ?? "").toLowerCase().includes(needle)
    }
    function namedInside(row: var): bool {
        return (row.children ?? []).some(child => named(child))
    }
    function matches(row: var): bool {
        return !filtering || named(row) || namedInside(row)
    }
    function matchesOnlyInside(row: var): bool {
        return filtering && !named(row) && namedInside(row)
    }
    function shownOf(groupId: string): var {
        return rowsOf(groupId).filter(row => matches(row))
    }
    function measure(row: var): real {
        return row.state === "off" ? -1 : row[fields[sortKey]] ?? 0
    }
    function ranked(rows: var, before: var): list<string> {
        const place = id => {
            const at = before.indexOf(id)
            return at < 0 ? rows.length : at
        }
        return rows.slice().sort((a, b) => {
            if (sortKey === "name")
                return a.name.localeCompare(b.name)
            const apart = measure(b) - measure(a)
            return Math.abs(apart) > sameBelow ? apart : place(a.id) - place(b.id)
        }).map(row => row.id)
    }
    function resort(): void {
        if (sortKey === "")
            return
        const next = {}
        for (const group of groups)
            next[group.id] = ranked(group.rows ?? [], sorted[group.id] ?? [])
        sorted = next
        every.restart()
    }

    onSortKeyChanged: resort()

    readonly property Timer every: Timer {
        interval: order.resortEveryMs
        repeat: true
        running: order.live && order.sortKey !== ""
        onTriggered: order.resort()
    }
}
