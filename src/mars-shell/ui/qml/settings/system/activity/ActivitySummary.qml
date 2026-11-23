pragma ComponentBehavior: Bound
import QtQuick

Group {
    id: card

    required property ActivityView page
    readonly property var summary: page.summary
    readonly property var energy: page.energy
    readonly property ActivityFormat format: page.format
    readonly property var cpu: summary.cpu ?? ({})
    readonly property var memory: summary.memory ?? ({})
    readonly property var gpu: summary.gpu ?? ({})
    readonly property var battery: summary.battery ?? null
    readonly property bool measured: !!energy.measured
    readonly property real percent: 100
    readonly property int gauges: 3
    readonly property int specColumns: 2
    readonly property real gaugeWidth: (inner.width - (gauges - 1) * Tokens.cardPad) / gauges
    readonly property real specWidth: (inner.width - (specColumns - 1) * specGap) / specColumns
    readonly property real specGap: 2 * Tokens.cardPad

    Item {
        width: card.width
        height: inner.implicitHeight + 2 * Tokens.cardPad
        Column {
            id: inner
            x: Tokens.cardPad
            y: Tokens.cardPad
            width: parent.width - 2 * Tokens.cardPad
            spacing: Tokens.cardPad

            Row {
                spacing: Tokens.cardPad
                RingGauge {
                    width: card.gaugeWidth
                    level: (card.cpu.percent ?? 0) / card.percent
                    inside: `${Math.round(card.cpu.percent ?? 0)}%`
                    label: "CPU"
                    main: card.cpu.cores ? card.format.counted(card.cpu.cores, "core", "cores") : ""
                    caption: card.cpu.model ?? ""
                }
                RingGauge {
                    width: card.gaugeWidth
                    level: card.memory.total_bytes > 0 ? card.memory.used_bytes / card.memory.total_bytes : 0
                    inside: `${Math.round(level * card.percent)}%`
                    label: "Memory"
                    main: `${card.format.bytes(card.memory.used_bytes ?? 0)} used`
                    caption: card.memory.total_bytes > 0 ? `of ${card.format.bytes(card.memory.total_bytes)}` : ""
                }
                RingGauge {
                    width: card.gaugeWidth
                    level: (card.gpu.busy_percent ?? 0) / card.percent
                    inside: `${Math.round(card.gpu.busy_percent ?? 0)}%`
                    label: "GPU"
                    main: card.gpu.name ?? ""
                    caption: card.gpu.memory_bytes > 0 ? `${card.format.bytes(card.gpu.memory_bytes)} of memory held` : ""
                }
            }
            Hairline { width: inner.width }
            Item {
                width: inner.width
                height: powerTitle.height
                Row {
                    id: powerTitle
                    spacing: Tokens.controlGap
                    Txt {
                        anchors.verticalCenter: parent.verticalCenter
                        role: "sub"
                        text: card.measured ? "Power now" : "Power"
                    }
                    GlyphButton {
                        id: infoButton
                        anchors.verticalCenter: parent.verticalCenter
                        visible: card.measured
                        glyph: Tokens.glyphInfo
                        tip: "How energy is counted"
                        onClicked: card.page.showEnergyInfo(infoButton)
                    }
                }
                Row {
                    anchors.right: parent.right
                    anchors.verticalCenter: parent.verticalCenter
                    spacing: Tokens.cardPad
                    Txt {
                        anchors.baseline: total.baseline
                        visible: card.battery !== null
                        role: "caption"
                        num: true
                        text: card.page.batteryLine
                    }
                    Txt {
                        id: total
                        visible: card.measured
                        role: "headline"
                        num: true
                        text: card.format.watts(card.energy.total_w)
                    }
                }
            }
            SplitBar {
                width: inner.width
                visible: card.measured
                parts: card.page.powerParts
            }
            Txt {
                width: inner.width
                visible: !card.measured
                role: "sub"
                wrapMode: Text.Wrap
                text: "Power isn't measured on this machine, so rows show Low, Medium or High instead of watts."
            }
            Hairline { width: inner.width }
            Grid {
                width: inner.width
                columns: card.specColumns
                columnSpacing: card.specGap
                rowSpacing: Tokens.controlGap
                Repeater {
                    model: card.page.specs.length
                    Item {
                        id: spec
                        required property int index
                        readonly property var fact: card.page.specs[index] ?? ["", ""]
                        width: card.specWidth
                        height: specName.implicitHeight
                        Txt {
                            id: specName
                            role: "sub"
                            text: spec.fact[0]
                        }
                        Txt {
                            anchors.right: parent.right
                            width: Math.min(implicitWidth, parent.width - specName.implicitWidth - Tokens.gap)
                            horizontalAlignment: Text.AlignRight
                            elide: Text.ElideRight
                            role: "meta"
                            color: Theme.fg
                            num: true
                            text: spec.fact[1]
                        }
                    }
                }
            }
        }
    }
}
