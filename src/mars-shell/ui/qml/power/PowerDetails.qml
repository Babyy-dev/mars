pragma ComponentBehavior: Bound
import QtQuick

Reveal {
    id: details

    required property Power panel
    required property real columnWidth

    vertical: true
    keepRoom: false
    open: details.panel.detailsOpen && details.panel.hasBattery

    Column {
        width: details.columnWidth
        Item { width: 1; height: Tokens.powerSectionGap }
        readonly property bool graph: (details.panel.detailState.history ?? []).length >= 2
        BatteryChart {
            visible: parent.graph
            width: parent.width
            height: Tokens.powerChartHeight
            history: details.panel.detailState.history ?? []
            hours: details.panel.historyHours
            gapAfter: 3 * details.panel.sampleEverySeconds
            capacity: details.panel.batteryState.battery ?? -1
            charging: !!details.panel.batteryState.charging
            limit: details.panel.batteryState.limit ?? 100
        }
        Item {
            visible: parent.graph
            width: parent.width
            height: axis0.implicitHeight + Tokens.powerAxisGap
            Txt { id: axis0; y: Tokens.powerAxisGap; role: "caption"; text: Format.ago(details.panel.historyHours * 3600) }
            Txt { y: Tokens.powerAxisGap; x: (parent.width - width) / 2; role: "caption"; text: `${details.panel.historyHours / 2}h` }
            Txt { y: Tokens.powerAxisGap; x: parent.width - width; role: "caption"; text: "now" }
        }
        Txt {
            visible: !parent.graph
            width: parent.width
            role: "meta"
            wrapMode: Text.Wrap
            text: "Collecting history · the graph fills in over the day"
        }
        Item { width: 1; height: Tokens.powerSectionGap }
        Grid {
            id: facts
            columns: 2
            columnSpacing: Tokens.powerFactsColumnGap
            rowSpacing: Tokens.powerFactsRowGap
            readonly property var entries: [["Charger", details.panel.detailState.charger], ["Last sleep", details.panel.detailState.last_sleep], ["Capacity", details.panel.detailState.capacity]]
                .filter(r => !!r[1])
            readonly property real keyWidth: Math.max(k0.implicitWidth, k1.implicitWidth, k2.implicitWidth)
            Txt { id: k0; visible: false; role: "meta"; text: "Charger" }
            Txt { id: k1; visible: false; role: "meta"; text: "Last sleep" }
            Txt { id: k2; visible: false; role: "meta"; text: "Capacity" }
            Repeater {
                model: facts.entries.length * 2
                Txt {
                    required property int index
                    readonly property var row: facts.entries[Math.floor(index / 2)]
                    readonly property bool key: index % 2 === 0
                    role: key ? "meta" : "caption"
                    width: key ? facts.keyWidth : details.columnWidth - facts.keyWidth - Tokens.powerFactsColumnGap
                    wrapMode: key ? Text.NoWrap : Text.Wrap
                    verticalAlignment: Text.AlignTop
                    text: row ? row[key ? 0 : 1] : ""
                }
            }
        }
    }
}
