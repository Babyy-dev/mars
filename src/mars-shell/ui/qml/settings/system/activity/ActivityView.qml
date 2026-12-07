pragma ComponentBehavior: Bound
import QtQuick

SettingsPage {
    id: view

    property var activity: ({})
    property bool live: true
    property string sortKey
    property var quitAsked: ({})
    readonly property var summary: activity.summary ?? ({})
    readonly property var energy: activity.energy ?? ({})
    readonly property var groups: activity.groups ?? []
    readonly property bool measured: !!energy.measured
    readonly property int justNowMs: 60000
    readonly property int hourSeconds: 3600
    readonly property var groupNames: [["mars", "Mars"], ["apps", "Apps"], ["system", "System"]]
    readonly property var columns: [
        { key: "cpu", text: "CPU" },
        { key: "memory", text: "Memory" },
        { key: "gpu", text: "GPU" },
        { key: "energy", text: "Energy" }
    ]
    readonly property list<string> strongLevels: ["medium", "high"]
    readonly property var offCells: columns.map(() => ({ text: "—", quiet: true }))
    readonly property var marsRows: order.rowsOf("mars")
    readonly property var specs: view.specLines()
    readonly property var powerParts: view.powerSplit()
    readonly property string batteryLine: view.batteryWords()

    readonly property ActivityFormat format: ActivityFormat {}
    readonly property ActivityOrder order: ActivityOrder {
        groups: view.groups
        live: view.live
        sortKey: view.sortKey
        filter: filterField.text
    }

    readonly property bool takesKeys: enabled && visible

    Component.onCompleted: takeKeys()
    onTakesKeysChanged: takeKeys()
    Keys.onPressed: event => {
        const letter = ListKeys.typedLetter(event)
        if (letter === "")
            return
        event.accepted = true
        filterField.setText(filterField.text + letter)
        filterField.focusField()
    }
    Keys.onEscapePressed: event => {
        event.accepted = filterField.text !== ""
        if (event.accepted)
            filterField.clear()
    }

    function takeKeys(): void {
        if (takesKeys)
            forceActiveFocus()
    }

    function cellsOf(row: var): var {
        if (row.state === "off" || (row.counted_in ?? null) !== null)
            return offCells
        return [
            { text: format.percent(row.cpu_percent), quiet: !(row.cpu_percent > 0) },
            { text: format.bytes(row.memory_bytes ?? 0) },
            { text: format.percent(row.gpu_percent), quiet: !(row.gpu_percent > 0),
              under: row.gpu_memory_bytes > 0 ? format.bytes(row.gpu_memory_bytes) : "" },
            { text: format.energy(row), quiet: !view.strongLevels.includes(row.energy_level) }
        ]
    }
    function childCellsOf(child: var): var {
        if (child.state === "off")
            return offCells
        if (child.kind === "window")
            return columns.map(() => ({ text: "" }))
        const cells = cellsOf(child)
        return !child.energy_level ? cells.slice(0, -1).concat([{ text: "" }]) : cells
    }
    function shareOf(part: real, whole: real): real {
        return whole > 0 && part > 0 ? Math.min(1, part / whole) : 0
    }
    function rowWithId(id: string): var {
        for (const group of groups) {
            const row = (group.rows ?? []).find(row => row.id === id)
            if (row)
                return row
        }
        return null
    }
    function sortBy(key: string): void {
        sortKey = sortKey === key ? "" : key
    }
    function sharesOf(row: var): var {
        const shares = [
            { name: "CPU", level: shareOf(row.cpu_percent, summary.cpu?.percent ?? 0) },
            { name: "Memory", level: shareOf(row.memory_bytes, summary.memory?.used_bytes ?? 0) },
            { name: "GPU", level: shareOf(row.gpu_percent, summary.gpu?.busy_percent ?? 0) }
        ]
        return measured ? shares.concat([{ name: "Power", level: shareOf(row.energy_w, energy.total_w ?? 0) }]) : shares
    }
    function totalsOf(rows: var): string {
        const on = rows.filter(row => row.state !== "off")
        const sum = field => on.reduce((total, row) => total + (row[field] ?? 0), 0)
        const parts = [format.percent(sum("cpu_percent")), format.bytes(sum("memory_bytes"))]
        return parts.join(" · ")
    }
    function dependentsOn(id: string): list<string> {
        return marsRows.filter(row => row.state === "on" && (row.requires ?? []).includes(id)).map(row => row.name)
    }
    function offNeedOf(row: var): string {
        const off = (row.requires ?? []).map(id => marsRows.find(other => other.id === id))
        return off.filter(other => other && other.state === "off").map(other => other.name).join(" and ")
    }
    function setFeature(id: string, on: bool, withDependents: bool, done: var): void {
        runFor(`activity.feature.${id}`, "activity.feature", { id: id, on: on, with_dependents: withDependents }, done)
    }
    function askOff(name: string, dependents: list<string>, control: Switch, answered: var): void {
        const others = dependents.join(" and ")
        menu.confirmWithAnswer(control, dependents.length === 1 ? "Turn Off Both" : "Turn Off All",
                               `${others} ${dependents.length === 1 ? "needs" : "need"} ${name} and turn${dependents.length === 1 ? "s" : ""} off with it.`, answered)
    }
    function askForceQuit(row: var, button: Item): void {
        quitAsked = row
        menu.overChoices = view.quitInfo
        menu.confirm(button, "Force Quit", "", () => view.run("activity.force_quit", { id: row.id }, null))
    }
    function showEnergyInfo(button: Item): void {
        menu.overChoices = view.energyInfo
        menu.under(button, [], "")
    }
    function groupWatts(id: string): real {
        return order.rowsOf(id).reduce((total, row) => total + (row.energy_w ?? 0), 0)
    }
    function powerSplit(): var {
        const parts = [
            { name: "Mars", value: groupWatts("mars"), look: "strong" },
            { name: "Apps", value: groupWatts("apps"), look: "medium" },
            { name: "System", value: groupWatts("system"), look: "light" },
            { name: "Idle floor", value: energy.idle_w ?? 0, look: "hatched" }
        ]
        if (energy.rest_w !== null && energy.rest_w !== undefined)
            parts.push({ name: "Screen, Wi-Fi, disk", value: energy.rest_w, look: "plain" })
        return parts.map(part => Object.assign(part, { text: format.watts(part.value) }))
    }
    function batteryWords(): string {
        const battery = summary.battery
        if (!battery)
            return ""
        const toFull = energy.hours_to_full ?? null
        if (battery.charging)
            return toFull > 0 ? `Battery ${battery.percent}%, charging, full in ${Format.duration(toFull * view.hourSeconds)}`
                              : `Battery ${battery.percent}%, charging`
        const hours = energy.hours_left
        return hours > 0 ? `Battery ${battery.percent}%, ${Format.duration(hours * view.hourSeconds)} left` : `Battery ${battery.percent}%`
    }
    function specLines(): var {
        const cpu = summary.cpu, disk = summary.disk, battery = summary.battery, screen = summary.screen
        return [
            ["Processor", cpu?.model ? `${cpu.model}, ${format.counted(cpu.cores, "core", "cores")}` : ""],
            ["Graphics", summary.gpu?.name ?? ""],
            ["AI accelerator", summary.npu?.name ?? ""],
            ["Memory", summary.memory?.total_bytes > 0 ? format.bytes(summary.memory.total_bytes) : ""],
            ["Storage", disk?.total_bytes > 0 ? `${format.bytes(disk.total_bytes)}, ${format.bytes(disk.used_bytes)} used` : ""],
            ["Battery", battery?.health_percent ? [`${battery.health_percent}% health`].concat(battery.cycles ? [format.counted(battery.cycles, "cycle", "cycles")] : []).join(", ") : ""],
            ["Screen", screen?.width ? `${screen.width} × ${screen.height}, ${Math.round(screen.refresh_hz)} Hz` : ""]
        ].filter(line => line[1] !== "")
    }

    readonly property Component energyInfo: Component {
        ActivityEnergyInfo { page: view }
    }
    readonly property Component quitInfo: Component {
        ActivityQuitInfo { row: view.quitAsked }
    }

    titleTrail: Field {
        id: filterField
        kind: "search"
        placeholder: "Filter"
        onKeyPressed: event => {
            if (event.key !== Qt.Key_Escape)
                return
            event.accepted = true
            if (filterField.text !== "")
                filterField.clear()
            else
                filterField.focus = false
        }
    }

    ActivitySummary {
        width: parent.width
        page: view
    }
    Gap {}
    SortHeads {
        width: parent.width
        within: view.scroller.flick
        pin: view.pin
        pinLine: view.pinLine
        columns: view.columns
        sortKey: view.sortKey
        onPicked: key => view.sortBy(key)
    }
    EmptyState {
        visible: view.order.filtering && !view.order.anyShown
        glyph: Tokens.glyphSearch
        text: `Nothing matches “${view.order.filter.trim()}”`
    }
    Repeater {
        model: view.groupNames
        ActivityGroup {
            required property var modelData
            width: parent.width
            groupId: modelData[0]
            name: modelData[1]
            page: view
        }
    }
    PageNote {
        topPadding: Tokens.pad
        role: "caption"
        text: "Numbers are averages over the last few seconds. Rows re-sort every 3 seconds at most, so nothing jumps under the pointer."
    }
    aside: Menu { id: menu }
}
