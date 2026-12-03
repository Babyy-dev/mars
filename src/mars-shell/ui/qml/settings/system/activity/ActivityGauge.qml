pragma ComponentBehavior: Bound
import QtQuick

Column {
    id: column

    required property ActivityView page
    required property string key
    required property var lastMinute
    required property real whole
    property alias level: gauge.level
    property alias inside: gauge.inside
    property alias label: gauge.label
    property alias main: gauge.main
    property alias caption: gauge.caption
    readonly property ActivityFormat format: page.format
    readonly property list<real> levels: column.lastMinute?.levels ?? []
    readonly property var tops: column.lastMinute?.tops ?? []
    readonly property int pointed: history.hoveredIndex
    readonly property bool looking: pointed >= 0
    readonly property bool lookingBack: looking && pointed < levels.length - 1
    readonly property var leader: (looking ? tops[pointed] : tops[tops.length - 1]) ?? null
    readonly property var leaderRow: leader ? page.rowWithId(leader.id) : null

    spacing: Tokens.pad

    function amountText(amount: real): string {
        return key === "memory" ? format.bytes(amount) : format.percent(amount)
    }
    function levelText(level: real): string {
        const value = level * whole
        return key === "memory" ? format.bytes(value) : `${Math.round(value)}%`
    }
    function readout(): string {
        if (!looking)
            return ""
        return `${levelText(levels[pointed] ?? 0)} · ${format.secondsAgo(levels.length - 1 - pointed)}`
    }

    RingGauge {
        id: gauge
        width: column.width
    }
    LevelHistory {
        id: history
        width: column.width
        caption: "Last minute"
        levels: column.levels
        readout: column.readout()
    }
    LeaderRow {
        width: column.width
        label: column.lookingBack ? "Used the most" : "Using the most"
        name: column.leader?.name ?? ""
        amount: column.leader ? column.amountText(column.leader.amount ?? 0) : ""
        glyph: column.leaderRow ? column.format.glyphOf(column.leaderRow) : ""
        iconNames: (column.leaderRow?.icon ?? "") !== "" ? [column.leaderRow.icon] : null
        selected: column.page.sortKey === column.key
        onClicked: column.page.sortBy(column.key)
    }
}
