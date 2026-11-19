pragma ComponentBehavior: Bound
import QtQuick

Popover {
    id: power
    name: "power"
    end: true
    contentReady: details.ready

    readonly property int cardWidth: 380
    readonly property int historyHours: 24
    readonly property int sampleEverySeconds: 120
    readonly property string chevron: "\u{F0140}"

    readonly property var batteryState: battery.data
    readonly property var modeState: mode.data
    readonly property var detailState: details.data
    readonly property bool hasBattery: !!batteryState.present
    readonly property bool hasModes: !!(modeState.profiles && modeState.profiles.length)
    property bool detailsOpen: false
    property string error: ""

    function reply(what: string): var {
        const log = Core.logged(`power: ${what}`)
        return (ok, r) => {
            log(ok, r)
            power.error = !ok && r.code === "failed" ? r.msg : ""
        }
    }
    function pickMode(id: string): void {
        if (id !== modeState.current)
            Core.call("power.mode", { name: id }, reply("mode"))
    }
    function setDetails(on: bool): void {
        detailsToggled = true
        detailsOpen = on
        Core.call("power.details_open", { on: on }, reply("details"))
    }

    Topic { id: battery; name: "power.battery" }
    Topic { id: mode; name: "power.mode" }
    Topic {
        id: details
        name: power.inUse ? "power.details" : ""
        onChanged: if (details.ready && power.isOpen && !power.detailsToggled) power.detailsOpen = !!details.data.open
    }
    property bool detailsToggled: false

    onOpening: {
        chargeLimit.reset()
        error = ""
        detailsToggled = false
    }
    onGone: chevronNudge.settle()

    onKeyPressed: event => {
        const n = event.key - Qt.Key_1
        if (hasModes && n >= 0 && n < modeState.profiles.length && !(event.modifiers & (Qt.ControlModifier | Qt.AltModifier))) {
            pickMode(modeState.profiles[n].id)
            event.accepted = true
        }
    }

    Glass {
        inset: Tokens.cardPad
        width: power.cardWidth
        height: col.implicitHeight + 2 * Tokens.cardPad + 2

        Column {
            id: col
            width: power.cardWidth - 2 * Tokens.cardPad - 2

            Item {
                width: parent.width
                height: Math.max(battGlyph.implicitHeight, battText.implicitHeight)
                Txt {
                    id: battGlyph
                    width: Math.max(Tokens.powerGlyphColumn, implicitWidth)
                    horizontalAlignment: Text.AlignHCenter
                    anchors.verticalCenter: parent.verticalCenter
                    font.family: Tokens.fontGlyph
                    size: Tokens.powerGlyphSize
                    text: power.batteryState.panel_glyph ?? ""
                }
                Column {
                    id: battText
                    x: battGlyph.width + Tokens.powerGlyphGap
                    width: parent.width - x
                    anchors.verticalCenter: parent.verticalCenter
                    Txt { objectName: "power.percent"; role: "display"; num: true; text: power.hasBattery ? `${power.batteryState.capacity}%` : "" }
                    Txt { role: "meta"; text: power.batteryState.detail ?? "" }
                }
            }
            Item { width: 1; height: Tokens.powerSectionGap }
            CapacityBar {
                width: parent.width
                capacity: power.batteryState.capacity ?? 0
                limit: power.batteryState.limit ?? 100
                color: power.batteryState.charging ? Theme.green : power.batteryState.low ? Theme.red : Theme.fg
            }

            Item {
                id: expander
                objectName: "power.expander"
                width: parent.width
                height: Tokens.powerSmallGap + Math.max(footer.implicitHeight, chevronNudge.implicitHeight)
                Txt {
                    id: footer
                    y: Tokens.powerSmallGap
                    role: "meta"
                    text: power.batteryState.footer ?? "Details"
                    color: Theme.alpha(Theme.fg, expHover.hovered ? Tokens.powerHoverAlpha : Tokens.secondaryAlpha)
                    Behavior on color { ColorAnimation { duration: Tokens.stateMs } }
                }
                Nudge {
                    id: chevronNudge
                    x: parent.width - width
                    y: Tokens.powerSmallGap
                    Txt { role: "minor"; font.family: Tokens.fontGlyph; text: power.chevron }
                }
                HoverHandler { id: expHover }
                TapHandler {
                    gesturePolicy: TapHandler.ReleaseWithinBounds
                    onTapped: power.setDetails(!power.detailsOpen)
                }
            }
            Connections {
                target: power
                function onDetailsOpenChanged() { chevronNudge.setAngle(power.detailsOpen ? 180 : 0, power.isOpen) }
            }

            PowerDetails { panel: power; columnWidth: col.width }
            PowerModes { panel: power; columnWidth: col.width }
            PowerChargeLimit { id: chargeLimit; panel: power }
            PowerFirmware { panel: power; columnWidth: col.width }

            Txt {
                topPadding: Tokens.powerRowGap
                width: parent.width
                visible: text !== ""
                role: "error"
                wrapMode: Text.Wrap
                text: power.error !== "" ? power.error : (power.modeState.error ?? "")
            }
        }
    }
}
